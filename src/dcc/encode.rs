use crate::DccError;
use crate::bitstream::{BitWriter, CRAZY_BIT_TABLE};
use super::DccFile;
use super::cells::{direction_cell_grid, frame_cell_grid};

const SIGNATURE: u8 = 0x74;
const VERSION: u8 = 6;
const TAG: u32 = 1;
const STREAM_SIZE_BITS: u8 = 20;
const CELL_SIZE: i32 = 4;

#[derive(Debug, Clone, Copy)]
struct BBox {
    min_x: i32,
    min_y: i32,
    max_x: i32,
    max_y: i32,
}

impl BBox {
    fn width(&self) -> i32 { self.max_x - self.min_x }
    fn height(&self) -> i32 { self.max_y - self.min_y }
}

fn bits_needed_unsigned(max_val: u32) -> u8 {
    if max_val == 0 { return 0; }
    32 - max_val.leading_zeros() as u8
}

fn bits_needed_signed(min_val: i32, max_val: i32) -> u8 {
    if min_val == 0 && max_val == 0 { return 0; }
    let pos = if max_val > 0 { bits_needed_unsigned(max_val as u32) + 1 } else { 0 };
    let neg = if min_val < 0 { bits_needed_unsigned((!min_val) as u32) + 1 } else { 0 };
    pos.max(neg)
}

fn crazy_bit_index(n: u8) -> u8 {
    for (i, &v) in CRAZY_BIT_TABLE.iter().enumerate() {
        if v >= n { return i as u8; }
    }
    15
}

fn validate_frames(dcc: &DccFile) -> Result<(u8, u32), DccError> {
    if dcc.directions.is_empty() {
        return Err(DccError::NoDirections);
    }
    let num_dirs = dcc.directions.len() as u8;
    if num_dirs > 32 { return Err(DccError::TooManyDirections(num_dirs)); }
    let frames_per_dir = dcc.directions[0].frames.len() as u32;
    if frames_per_dir > 256 { return Err(DccError::TooManyFrames(frames_per_dir)); }
    for (i, dir) in dcc.directions.iter().enumerate() {
        if dir.frames.len() != frames_per_dir as usize {
            return Err(DccError::FrameCountMismatch {
                direction: i,
                expected: frames_per_dir as usize,
                actual: dir.frames.len(),
            });
        }
        for (j, f) in dir.frames.iter().enumerate() {
            let expected = f.width.checked_mul(f.height)
                .ok_or(DccError::ArithmeticOverflow)? as usize;
            if f.pixels.len() != expected {
                return Err(DccError::PixelBufferSizeMismatch {
                    direction: i,
                    frame: j,
                    expected,
                    actual: f.pixels.len(),
                });
            }
        }
    }
    Ok((num_dirs, frames_per_dir))
}

pub fn encode(dcc: &DccFile) -> Result<Vec<u8>, DccError> {
    let (num_dirs, frames_per_dir) = validate_frames(dcc)?;

    let mut dir_datas: Vec<Vec<u8>> = Vec::with_capacity(num_dirs as usize);
    for dir in &dcc.directions {
        dir_datas.push(encode_direction(dir)?);
    }

    let file_header_size = 15 + (num_dirs as usize) * 4;
    let mut dir_offsets = Vec::with_capacity(num_dirs as usize);
    let mut current_offset = file_header_size;
    for dd in &dir_datas {
        dir_offsets.push(current_offset as u32);
        current_offset += dd.len();
    }
    let total_size_coded: u32 = dir_datas.iter().map(|d| d.len() as u32).sum();

    let mut out = Vec::with_capacity(current_offset);
    out.push(SIGNATURE);
    out.push(VERSION);
    out.push(num_dirs);
    out.extend_from_slice(&frames_per_dir.to_le_bytes());
    out.extend_from_slice(&TAG.to_le_bytes());
    out.extend_from_slice(&total_size_coded.to_le_bytes());
    for off in &dir_offsets { out.extend_from_slice(&off.to_le_bytes()); }
    for dd in dir_datas { out.extend(dd); }
    Ok(out)
}

/// Simulate the decoder's displacement decode to compute the entry values.
/// `sorted_nonzero` must be sorted ascending.
/// Returns the 4-value entry and the displacements to encode.
fn compute_entry_and_displacements(sorted_nonzero: &[u8]) -> ([u8; 4], Vec<u8>) {
    let n = sorted_nonzero.len().min(4);

    // Compute displacements
    let mut displacements = Vec::new();
    let mut last: u8 = 0;
    for &val in &sorted_nonzero[..n] {
        let diff = val.wrapping_sub(last);
        let mut remaining = diff;
        while remaining >= 15 {
            displacements.push(15u8);
            remaining -= 15;
        }
        displacements.push(remaining);
        last = val;
    }
    if n < 4 {
        displacements.push(0);
    }

    // Simulate decoder to get entry
    let mut pixel_stack = [0u8; 4];
    let mut decoded_pixels = 0usize;
    let mut sim_last: u8 = 0;
    for &val in sorted_nonzero.iter().take(4) {
        pixel_stack[decoded_pixels] = val;
        if val == sim_last {
            pixel_stack[decoded_pixels] = 0;
            break;
        }
        sim_last = val;
        decoded_pixels += 1;
    }

    // Reverse merge with mask=0x0F
    let mut entry = [0u8; 4];
    let mut cur_idx = decoded_pixels as i32 - 1;
    for slot in &mut entry {
        if cur_idx >= 0 {
            *slot = pixel_stack[cur_idx as usize];
            cur_idx -= 1;
        }
    }

    (entry, displacements)
}

fn encode_direction(dir: &super::DccDirection) -> Result<Vec<u8>, DccError> {
    let frames = &dir.frames;

    // Compute bounding boxes
    let mut fboxes = Vec::with_capacity(frames.len());
    let mut db = BBox { min_x: i32::MAX, min_y: i32::MAX, max_x: i32::MIN, max_y: i32::MIN };
    for f in frames {
        let min_y = f.y_offset - f.height as i32 + 1;
        let fb = BBox { min_x: f.x_offset, min_y, max_x: f.x_offset + f.width as i32, max_y: min_y + f.height as i32 };
        db.min_x = db.min_x.min(fb.min_x); db.min_y = db.min_y.min(fb.min_y);
        db.max_x = db.max_x.max(fb.max_x); db.max_y = db.max_y.max(fb.max_y);
        fboxes.push(fb);
    }

    let dw = db.width();
    let dh = db.height();
    let dg = direction_cell_grid(dw, dh);
    let total_dir_cells = dg.h_cells * dg.v_cells;

    // Build palette
    let mut palette_used = [false; 256];
    for f in frames { for &p in &f.pixels { palette_used[p as usize] = true; } }
    let mut palette_entries: Vec<u8> = Vec::new();
    for (i, &used) in palette_used.iter().enumerate() { if used { palette_entries.push(i as u8); } }
    let mut rev_palette = [0u8; 256];
    for (ci, &ai) in palette_entries.iter().enumerate() { rev_palette[ai as usize] = ci as u8; }

    // Bitstreams: pcd_s1 for Stage 1 displacements, pcd_s2 for Stage 2 pixel codes
    let mut ec_bw = BitWriter::new();
    let mut pm_bw = BitWriter::new();
    let mut pcd_s1 = BitWriter::new();
    let mut pcd_s2 = BitWriter::new();

    // Direction cell state (mirrors decoder's Stage 2 tracking)
    struct DCState { last_w: i32, last_h: i32, last_x: i32, last_y: i32 }
    let mut dcs: Vec<DCState> = (0..total_dir_cells)
        .map(|_| DCState { last_w: -1, last_h: -1, last_x: -1, last_y: -1 })
        .collect();

    // Direction pixel buffer - tracks what the decoder's dir_pixels would look like
    let mut dir_pixels = vec![0u8; (dw * dh) as usize];

    // Whether each direction cell has been encountered before
    let mut cell_seen = vec![false; total_dir_cells];

    // Single pass: determine equal cells, build entries, track dir_pixels
    for (fi, f) in frames.iter().enumerate() {
        let fb = &fboxes[fi];
        let fg = frame_cell_grid(f.width as i32, f.height as i32, fb.min_x, fb.min_y, db.min_x, db.min_y);
        let ocx = ((fb.min_x - db.min_x) / CELL_SIZE) as usize;
        let ocy = ((fb.min_y - db.min_y) / CELL_SIZE) as usize;
        let fpx = (fb.min_x - db.min_x) as usize;
        let fpy = (fb.min_y - db.min_y) as usize;

        let mut cyo = 0usize;
        for cy in 0..fg.v_cells {
            let ch = fg.cell_heights[cy] as usize;
            let mut cxo = 0usize;
            for cx in 0..fg.h_cells {
                let cw = fg.cell_widths[cx] as usize;
                let dc = (ocx + cx) + (ocy + cy) * dg.h_cells;
                let cxd = fpx + cxo;
                let cyd = fpy + cyo;

                // Extract actual cell pixels from frame
                let mut cell_px: Vec<u8> = Vec::with_capacity(cw * ch);
                for row in 0..ch {
                    for col in 0..cw {
                        cell_px.push(f.pixels[(cyo + row) * f.width as usize + cxo + col]);
                    }
                }

                if cell_seen[dc] {
                    // Subsequent encounter: check what decoder would produce
                    let d = &dcs[dc];
                    let decoder_equal = if d.last_w == cw as i32 && d.last_h == ch as i32 {
                        // Decoder would copy from previous position
                        let mut matches = true;
                        for row in 0..ch {
                            for col in 0..cw {
                                let op = (d.last_y as usize + row) * dw as usize + d.last_x as usize + col;
                                if dir_pixels[op] != cell_px[row * cw + col] {
                                    matches = false;
                                    break;
                                }
                            }
                            if !matches { break; }
                        }
                        matches
                    } else {
                        // Decoder would fill with zeros (dimension mismatch)
                        cell_px.iter().all(|&p| p == 0)
                    };

                    if decoder_equal {
                        ec_bw.write_bool(true);
                        // Update dir_pixels via copy (same as decoder)
                        if d.last_w == cw as i32 && d.last_h == ch as i32 {
                            for row in 0..ch {
                                for col in 0..cw {
                                    let op = (d.last_y as usize + row) * dw as usize + d.last_x as usize + col;
                                    let np = (cyd + row) * dw as usize + cxd + col;
                                    dir_pixels[np] = dir_pixels[op];
                                }
                            }
                        } else {
                            for row in 0..ch {
                                for col in 0..cw {
                                    dir_pixels[(cyd + row) * dw as usize + cxd + col] = 0;
                                }
                            }
                        }
                        dcs[dc] = DCState { last_w: cw as i32, last_h: ch as i32, last_x: cxd as i32, last_y: cyd as i32 };
                        cxo += cw;
                        continue;
                    }

                    // Not equal
                    ec_bw.write_bool(false);
                    pm_bw.write_unsigned(0x0F, 4);
                }

                // First encounter or non-equal subsequent: create entry
                let compact_px: Vec<u8> = cell_px.iter().map(|&p| rev_palette[p as usize]).collect();
                let mut all_distinct: Vec<u8> = compact_px.clone();
                all_distinct.sort();
                all_distinct.dedup();
                let sorted_nz: Vec<u8> = all_distinct.iter().copied().filter(|&v| v != 0).collect();

                let (entry, disps) = compute_entry_and_displacements(&sorted_nz);
                for &d in &disps { pcd_s1.write_unsigned(d as u32, 4); }

                // Remap entry through palette for Stage 2
                let mut remapped = entry;
                for v in &mut remapped {
                    let idx = *v as usize;
                    if idx < palette_entries.len() {
                        *v = palette_entries[idx];
                    }
                }

                // Generate Stage 2 pixel codes immediately
                if remapped[0] != remapped[1] {
                    let btr = if remapped[1] == remapped[2] { 1u8 } else { 2u8 };
                    for row in 0..ch {
                        for col in 0..cw {
                            let pixel = cell_px[row * cw + col];
                            let idx = remapped.iter().position(|&v| v == pixel).unwrap_or(0);
                            pcd_s2.write_unsigned(idx as u32, btr);
                        }
                    }
                }

                // Update dir_pixels with actual pixel data
                for row in 0..ch {
                    for col in 0..cw {
                        dir_pixels[(cyd + row) * dw as usize + cxd + col] = cell_px[row * cw + col];
                    }
                }

                cell_seen[dc] = true;
                dcs[dc] = DCState { last_w: cw as i32, last_h: ch as i32, last_x: cxd as i32, last_y: cyd as i32 };
                cxo += cw;
            }
            cyo += ch;
        }
    }

    // Concatenate pcd streams: Stage 1 displacements + Stage 2 pixel codes
    let s1_len = pcd_s1.len();
    let s1_bytes = pcd_s1.into_bytes();
    let s2_len = pcd_s2.len();
    let s2_bytes = pcd_s2.into_bytes();
    let mut pcd_bw = BitWriter::new();
    pcd_bw.append_bits(&s1_bytes, s1_len);
    pcd_bw.append_bits(&s2_bytes, s2_len);

    // Compute frame header bit widths
    let (mut max_w, mut max_h) = (0u32, 0u32);
    let (mut min_xo, mut max_xo) = (0i32, 0i32);
    let (mut min_yo, mut max_yo) = (0i32, 0i32);
    for f in frames {
        max_w = max_w.max(f.width); max_h = max_h.max(f.height);
        min_xo = min_xo.min(f.x_offset); max_xo = max_xo.max(f.x_offset);
        min_yo = min_yo.min(f.y_offset); max_yo = max_yo.max(f.y_offset);
    }

    let w_idx = crazy_bit_index(bits_needed_unsigned(max_w));
    let h_idx = crazy_bit_index(bits_needed_unsigned(max_h));
    let xo_idx = crazy_bit_index(bits_needed_signed(min_xo, max_xo));
    let yo_idx = crazy_bit_index(bits_needed_signed(min_yo, max_yo));

    let ec_len = ec_bw.len() as u32;
    let pm_len = pm_bw.len() as u32;
    let pcd_len = pcd_bw.len();
    let ec_bytes = ec_bw.into_bytes();
    let pm_bytes = pm_bw.into_bytes();
    let pcd_bytes = pcd_bw.into_bytes();

    // Assemble direction bitstream
    let mut bs = BitWriter::new();

    // compression_flags = 0x02 (equal cells, no raw pixel)
    bs.write_unsigned(0x02, 2);
    bs.write_unsigned(0, 4); // variable0 = 0 bits
    bs.write_unsigned(w_idx as u32, 4);
    bs.write_unsigned(h_idx as u32, 4);
    bs.write_unsigned(xo_idx as u32, 4);
    bs.write_unsigned(yo_idx as u32, 4);
    bs.write_unsigned(0, 4); // optional = 0 bits
    bs.write_unsigned(0, 4); // coded_bytes = 0 bits

    let aw = CRAZY_BIT_TABLE[w_idx as usize];
    let ah = CRAZY_BIT_TABLE[h_idx as usize];
    let axo = CRAZY_BIT_TABLE[xo_idx as usize];
    let ayo = CRAZY_BIT_TABLE[yo_idx as usize];

    for f in frames {
        bs.write_unsigned(f.width, aw);
        bs.write_unsigned(f.height, ah);
        bs.write_signed(f.x_offset, axo);
        bs.write_signed(f.y_offset, ayo);
        bs.write_bool(f.bottom_up);
    }

    // Stream sizes
    bs.write_unsigned(ec_len, STREAM_SIZE_BITS);
    bs.write_unsigned(pm_len, STREAM_SIZE_BITS);

    // PixelValuesKey
    for &used in &palette_used { bs.write_bool(used); }

    // Sub-streams
    bs.append_bits(&ec_bytes, ec_len as usize);
    bs.append_bits(&pm_bytes, pm_len as usize);
    bs.append_bits(&pcd_bytes, pcd_len);

    let bs_bytes = bs.into_bytes();
    let out_size_coded = bs_bytes.len() as u32;

    let mut result = Vec::with_capacity(4 + bs_bytes.len());
    result.extend_from_slice(&out_size_coded.to_le_bytes());
    result.extend(bs_bytes);
    Ok(result)
}
