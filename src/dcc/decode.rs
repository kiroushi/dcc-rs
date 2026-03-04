use crate::DccError;
use crate::bitstream::{BitReader, CRAZY_BIT_TABLE};
use super::cells::{direction_cell_grid, frame_cell_grid};
use super::{DccDirection, DccFile, DccFrame};

const SIGNATURE: u8 = 0x74;
const VERSION: u8 = 6;
const TAG: u32 = 1;
const STREAM_SIZE_BITS: u8 = 20;
const CELL_SIZE: i32 = 4;

/// Maximum allocation size (256 MB) to prevent untrusted input from causing OOM.
const MAX_ALLOC: usize = 256 * 1024 * 1024;

/// Maximum displacement nibble iterations to prevent infinite loops on malformed data.
const MAX_DISPLACEMENT_ITERS: usize = 256;

/// Pixel mask popcount lookup for 4-bit values.
const PIXEL_MASK_LOOKUP: [usize; 16] = [0, 1, 1, 2, 1, 2, 2, 3, 1, 2, 2, 3, 2, 3, 3, 4];

#[derive(Debug, Clone, Copy)]
struct FrameHeader {
    width: u32,
    height: u32,
    x_offset: i32,
    y_offset: i32,
    optional_bytes: u32,
    _coded_bytes: u32,
    bottom_up: bool,
}

#[derive(Debug, Clone, Copy)]
struct BoundingBox {
    min_x: i32,
    min_y: i32,
    max_x: i32,
    max_y: i32,
}

impl BoundingBox {
    fn width(&self) -> i32 {
        self.max_x - self.min_x
    }
    fn height(&self) -> i32 {
        self.max_y - self.min_y
    }
}

#[derive(Clone)]
struct PixelBufferEntry {
    value: [u8; 4],
    frame: i32,
    frame_cell_index: i32,
}

struct DirCell {
    last_w: i32,
    last_h: i32,
    last_x: i32,
    last_y: i32,
}

pub fn decode(data: &[u8]) -> Result<DccFile, DccError> {
    if data.len() < 15 {
        return Err(DccError::BufferTooSmall {
            needed: 15,
            available: data.len(),
        });
    }

    let signature = data[0];
    if signature != SIGNATURE {
        return Err(DccError::InvalidSignature(signature));
    }

    let version = data[1];
    if version != VERSION {
        return Err(DccError::InvalidVersion(version));
    }

    let num_dirs = data[2];
    if num_dirs > 32 {
        return Err(DccError::TooManyDirections(num_dirs));
    }

    let frames_per_dir = u32::from_le_bytes([data[3], data[4], data[5], data[6]]);
    if frames_per_dir > 256 {
        return Err(DccError::TooManyFrames(frames_per_dir));
    }

    let tag = u32::from_le_bytes([data[7], data[8], data[9], data[10]]);
    if tag != TAG {
        return Err(DccError::InvalidTag(tag));
    }

    // _total_size_coded at bytes 11..15 (not needed for decoding)

    let header_size = 15 + (num_dirs as usize) * 4;
    if data.len() < header_size {
        return Err(DccError::BufferTooSmall {
            needed: header_size,
            available: data.len(),
        });
    }

    let mut dir_offsets = Vec::with_capacity(num_dirs as usize);
    for i in 0..num_dirs as usize {
        let off = 15 + i * 4;
        let offset = u32::from_le_bytes([data[off], data[off + 1], data[off + 2], data[off + 3]]);
        let offset = offset as usize;
        // Validate direction offset is within bounds (need at least 4 bytes for OutSizeCoded)
        if offset.checked_add(4).is_none_or(|end| end > data.len()) {
            return Err(DccError::BufferTooSmall {
                needed: offset.saturating_add(4),
                available: data.len(),
            });
        }
        dir_offsets.push(offset);
    }

    let mut directions = Vec::with_capacity(num_dirs as usize);
    for dir_offset in &dir_offsets {
        let dir = decode_direction(data, *dir_offset, frames_per_dir)?;
        directions.push(dir);
    }

    Ok(DccFile {
        version,
        directions,
    })
}

fn decode_direction(
    data: &[u8],
    offset: usize,
    frames_per_dir: u32,
) -> Result<DccDirection, DccError> {
    // OutSizeCoded: 4 bytes LE, NOT from bitstream
    let _out_size_coded =
        u32::from_le_bytes([data[offset], data[offset + 1], data[offset + 2], data[offset + 3]]);

    // Bitstream starts after OutSizeCoded
    let mut bs = BitReader::from_byte_offset(data, offset + 4)?;

    // Direction header
    let compression_flags = bs.read_unsigned(2)?;
    let variable0_bits = CRAZY_BIT_TABLE[bs.read_unsigned(4)? as usize];
    let width_bits = CRAZY_BIT_TABLE[bs.read_unsigned(4)? as usize];
    let height_bits = CRAZY_BIT_TABLE[bs.read_unsigned(4)? as usize];
    let x_offset_bits = CRAZY_BIT_TABLE[bs.read_unsigned(4)? as usize];
    let y_offset_bits = CRAZY_BIT_TABLE[bs.read_unsigned(4)? as usize];
    let optional_data_bits = CRAZY_BIT_TABLE[bs.read_unsigned(4)? as usize];
    let coded_bytes_bits = CRAZY_BIT_TABLE[bs.read_unsigned(4)? as usize];

    let has_raw_pixel = (compression_flags & 1) != 0;
    let has_equal_cells = (compression_flags & 2) != 0;

    // Frame headers
    let mut frame_headers = Vec::with_capacity(frames_per_dir as usize);
    for _ in 0..frames_per_dir {
        let _variable0 = bs.read_unsigned(variable0_bits)?;
        let width = bs.read_unsigned(width_bits)?;
        let height = bs.read_unsigned(height_bits)?;
        let x_offset = bs.read_signed(x_offset_bits)?;
        let y_offset = bs.read_signed(y_offset_bits)?;
        let optional_bytes = bs.read_unsigned(optional_data_bits)?;
        let coded_bytes = bs.read_unsigned(coded_bytes_bits)?;
        let bottom_up = bs.read_bool()?;

        if bottom_up {
            return Err(DccError::UnsupportedBottomUp);
        }
        if optional_bytes > 0 {
            return Err(DccError::UnsupportedOptionalData);
        }

        frame_headers.push(FrameHeader {
            width,
            height,
            x_offset,
            y_offset,
            optional_bytes,
            _coded_bytes: coded_bytes,
            bottom_up,
        });
    }

    // Compute frame bounding boxes and direction bounding box using checked arithmetic
    let mut frame_boxes = Vec::with_capacity(frame_headers.len());
    let mut dir_box = BoundingBox {
        min_x: i32::MAX,
        min_y: i32::MAX,
        max_x: i32::MIN,
        max_y: i32::MIN,
    };

    for fh in &frame_headers {
        let h = fh.height as i32;
        let w = fh.width as i32;
        let min_y = fh.y_offset.checked_sub(h).and_then(|v| v.checked_add(1))
            .ok_or(DccError::ArithmeticOverflow)?;
        let min_x = fh.x_offset;
        let max_x = min_x.checked_add(w).ok_or(DccError::ArithmeticOverflow)?;
        let max_y = min_y.checked_add(h).ok_or(DccError::ArithmeticOverflow)?;
        let fb = BoundingBox {
            min_x,
            min_y,
            max_x,
            max_y,
        };
        dir_box.min_x = dir_box.min_x.min(fb.min_x);
        dir_box.min_y = dir_box.min_y.min(fb.min_y);
        dir_box.max_x = dir_box.max_x.max(fb.max_x);
        dir_box.max_y = dir_box.max_y.max(fb.max_y);
        frame_boxes.push(fb);
    }

    // Skip optional data bytes (align + read)
    for fh in &frame_headers {
        if fh.optional_bytes > 0 {
            bs.align_to_byte();
            bs.skip(fh.optional_bytes as usize * 8)?;
        }
    }

    // Bitstream sizes (20 bits each)
    let equal_cells_size = if has_equal_cells {
        bs.read_unsigned(STREAM_SIZE_BITS)?
    } else {
        0
    };
    let pixel_mask_size = bs.read_unsigned(STREAM_SIZE_BITS)?;
    let encoding_type_size = if has_raw_pixel {
        bs.read_unsigned(STREAM_SIZE_BITS)?
    } else {
        0
    };
    let raw_pixel_size = if has_raw_pixel {
        bs.read_unsigned(STREAM_SIZE_BITS)?
    } else {
        0
    };

    // PixelValuesKey: 256 individual bits
    let mut palette_entries = Vec::new();
    for idx in 0..256u16 {
        if bs.read_bool()? {
            palette_entries.push(idx as u8);
        }
    }

    // Fork 5 sub-streams at bit-level offsets
    let mut ec = bs.fork(equal_cells_size as usize)?;
    let mut pm = bs.fork(pixel_mask_size as usize)?;
    let mut et = bs.fork(encoding_type_size as usize)?;
    let mut rpc = bs.fork(raw_pixel_size as usize)?;
    // pcd starts here (after all 4 named sub-streams)
    let mut pcd = bs.clone();

    let pcd_start = pcd.bit_position();

    // Direction cell grid
    let dir_w = dir_box.width();
    let dir_h = dir_box.height();
    let dir_grid = direction_cell_grid(dir_w, dir_h);
    let total_dir_cells = dir_grid.h_cells.checked_mul(dir_grid.v_cells)
        .ok_or(DccError::ArithmeticOverflow)?;

    // Pixel buffer
    let mut pixel_buffer: Vec<PixelBufferEntry> = Vec::new();
    let mut cell_buffer: Vec<Option<usize>> = vec![None; total_dir_cells]; // index into pixel_buffer

    // Stage 1: Fill pixel buffer
    for (frame_idx, fh) in frame_headers.iter().enumerate() {
        let fb = &frame_boxes[frame_idx];
        let fg = frame_cell_grid(
            fh.width as i32,
            fh.height as i32,
            fb.min_x,
            fb.min_y,
            dir_box.min_x,
            dir_box.min_y,
        );

        let origin_cell_x = ((fb.min_x - dir_box.min_x) / CELL_SIZE) as usize;
        let origin_cell_y = ((fb.min_y - dir_box.min_y) / CELL_SIZE) as usize;

        let mut frame_cell_idx = 0;
        for cy in 0..fg.v_cells {
            for cx in 0..fg.h_cells {
                let dir_cell = (origin_cell_x + cx)
                    .checked_add((origin_cell_y + cy).checked_mul(dir_grid.h_cells)
                        .ok_or(DccError::ArithmeticOverflow)?)
                    .ok_or(DccError::ArithmeticOverflow)?;
                if dir_cell >= total_dir_cells {
                    return Err(DccError::ArithmeticOverflow);
                }

                let pixel_mask = if cell_buffer[dir_cell].is_some() {
                    // Cell seen before
                    if equal_cells_size > 0 && ec.read_bool()? {
                        // Equal cells - no pixel buffer entry
                        frame_cell_idx += 1;
                        continue;
                    }
                    pm.read_unsigned(4)? as u8
                } else {
                    0x0F
                };

                let num_pixel_bits = PIXEL_MASK_LOOKUP[pixel_mask as usize];

                let encoding_type = if num_pixel_bits != 0 && encoding_type_size > 0 {
                    et.read_bool()?
                } else {
                    false
                };

                // Decode pixel stack
                let mut pixel_stack = [0u8; 4];
                let mut decoded_pixels = 0usize;
                let mut last_pixel = 0u8;

                for _ in 0..num_pixel_bits {
                    if encoding_type {
                        // Raw: 8 bits from rpc
                        pixel_stack[decoded_pixels] = rpc.read_unsigned(8)? as u8;
                    } else {
                        // Displacement encoding
                        pixel_stack[decoded_pixels] = last_pixel;
                        let mut displacement = pcd.read_unsigned(4)? as u8;
                        pixel_stack[decoded_pixels] =
                            pixel_stack[decoded_pixels].wrapping_add(displacement);
                        let mut iters = 0usize;
                        while displacement == 15 {
                            iters += 1;
                            if iters > MAX_DISPLACEMENT_ITERS {
                                return Err(DccError::BitStreamExhausted);
                            }
                            displacement = pcd.read_unsigned(4)? as u8;
                            pixel_stack[decoded_pixels] =
                                pixel_stack[decoded_pixels].wrapping_add(displacement);
                        }
                    }

                    if pixel_stack[decoded_pixels] == last_pixel {
                        pixel_stack[decoded_pixels] = 0;
                        break;
                    } else {
                        last_pixel = pixel_stack[decoded_pixels];
                        decoded_pixels += 1;
                    }
                }

                // Build new entry by merging with old entry
                let old_entry = cell_buffer[dir_cell].map(|idx| pixel_buffer[idx].value);
                let mut new_value = [0u8; 4];
                let mut cur_idx = decoded_pixels as i32 - 1;

                for i in 0..4 {
                    if (pixel_mask & (1 << i)) != 0 {
                        if cur_idx >= 0 {
                            new_value[i] = pixel_stack[cur_idx as usize];
                            cur_idx -= 1;
                        }
                        // else stays 0
                    } else if let Some(old) = old_entry {
                        new_value[i] = old[i];
                    }
                }

                pixel_buffer.push(PixelBufferEntry {
                    value: new_value,
                    frame: frame_idx as i32,
                    frame_cell_index: frame_cell_idx,
                });
                cell_buffer[dir_cell] = Some(pixel_buffer.len() - 1);
                frame_cell_idx += 1;
            }
        }
    }

    // Remap through palette entries
    for entry in &mut pixel_buffer {
        for v in &mut entry.value {
            let idx = *v as usize;
            if idx < palette_entries.len() {
                *v = palette_entries[idx];
            } else if idx > 0 {
                return Err(DccError::InvalidPixelValue(*v));
            }
        }
    }

    // Stage 2: Construct frames
    // Validate allocation size
    let dir_pixels_size = (dir_w as usize).checked_mul(dir_h as usize)
        .ok_or(DccError::ArithmeticOverflow)?;
    if dir_pixels_size > MAX_ALLOC {
        return Err(DccError::AllocationTooLarge { requested: dir_pixels_size });
    }
    let mut dir_pixels = vec![0u8; dir_pixels_size];

    // Reset direction cells
    let mut dir_cells: Vec<DirCell> = (0..total_dir_cells)
        .map(|_| DirCell {
            last_w: -1,
            last_h: -1,
            last_x: -1,
            last_y: -1,
        })
        .collect();

    let mut frames = Vec::with_capacity(frames_per_dir as usize);
    let mut pb_idx = 0usize;

    for (frame_idx, fh) in frame_headers.iter().enumerate() {
        let fb = &frame_boxes[frame_idx];
        let fg = frame_cell_grid(
            fh.width as i32,
            fh.height as i32,
            fb.min_x,
            fb.min_y,
            dir_box.min_x,
            dir_box.min_y,
        );

        let origin_cell_x = ((fb.min_x - dir_box.min_x) / CELL_SIZE) as usize;
        let origin_cell_y = ((fb.min_y - dir_box.min_y) / CELL_SIZE) as usize;

        let frame_pixel_x = (fb.min_x - dir_box.min_x) as usize;
        let frame_pixel_y = (fb.min_y - dir_box.min_y) as usize;

        let frame_alloc = (fh.width as usize).checked_mul(fh.height as usize)
            .ok_or(DccError::ArithmeticOverflow)?;
        if frame_alloc > MAX_ALLOC {
            return Err(DccError::AllocationTooLarge { requested: frame_alloc });
        }
        let mut frame_pixels = vec![0u8; frame_alloc];

        let mut cell_y_offset = 0usize;
        for cy in 0..fg.v_cells {
            let cell_h = fg.cell_heights[cy] as usize;
            let mut cell_x_offset = 0usize;

            for cx in 0..fg.h_cells {
                let cell_w = fg.cell_widths[cx] as usize;
                let dir_cell = (origin_cell_x + cx) + (origin_cell_y + cy) * dir_grid.h_cells;

                let cell_x_in_dir = frame_pixel_x + cell_x_offset;
                let cell_y_in_dir = frame_pixel_y + cell_y_offset;

                let is_equal = pb_idx >= pixel_buffer.len()
                    || pixel_buffer[pb_idx].frame != frame_idx as i32
                    || pixel_buffer[pb_idx].frame_cell_index != (cy * fg.h_cells + cx) as i32;

                if is_equal {
                    // Equal cell: copy from old position or clear
                    let dc = &dir_cells[dir_cell];
                    if dc.last_w == cell_w as i32 && dc.last_h == cell_h as i32 {
                        for row in 0..cell_h {
                            for col in 0..cell_w {
                                let old_pos =
                                    (dc.last_y as usize + row) * dir_w as usize + dc.last_x as usize + col;
                                let new_pos =
                                    (cell_y_in_dir + row) * dir_w as usize + cell_x_in_dir + col;
                                let pixel = *dir_pixels.get(old_pos)
                                    .ok_or(DccError::ArithmeticOverflow)?;
                                *dir_pixels.get_mut(new_pos)
                                    .ok_or(DccError::ArithmeticOverflow)? = pixel;

                                let frame_pos =
                                    (cell_y_offset + row) * fh.width as usize + cell_x_offset + col;
                                *frame_pixels.get_mut(frame_pos)
                                    .ok_or(DccError::ArithmeticOverflow)? = pixel;
                            }
                        }
                    } else {
                        for row in 0..cell_h {
                            for col in 0..cell_w {
                                let new_pos =
                                    (cell_y_in_dir + row) * dir_w as usize + cell_x_in_dir + col;
                                *dir_pixels.get_mut(new_pos)
                                    .ok_or(DccError::ArithmeticOverflow)? = 0;

                                let frame_pos =
                                    (cell_y_offset + row) * fh.width as usize + cell_x_offset + col;
                                *frame_pixels.get_mut(frame_pos)
                                    .ok_or(DccError::ArithmeticOverflow)? = 0;
                            }
                        }
                    }
                } else {
                    // Normal cell: decode from pixel buffer entry
                    let pbe = &pixel_buffer[pb_idx];
                    if pbe.value[0] == pbe.value[1] {
                        // Solid fill
                        let fill = pbe.value[0];
                        for row in 0..cell_h {
                            for col in 0..cell_w {
                                let new_pos =
                                    (cell_y_in_dir + row) * dir_w as usize + cell_x_in_dir + col;
                                *dir_pixels.get_mut(new_pos)
                                    .ok_or(DccError::ArithmeticOverflow)? = fill;

                                let frame_pos =
                                    (cell_y_offset + row) * fh.width as usize + cell_x_offset + col;
                                *frame_pixels.get_mut(frame_pos)
                                    .ok_or(DccError::ArithmeticOverflow)? = fill;
                            }
                        }
                    } else {
                        // Read pixel indices from pcd stream
                        let bits_to_read = if pbe.value[1] == pbe.value[2] {
                            1u8
                        } else {
                            2u8
                        };

                        for row in 0..cell_h {
                            for col in 0..cell_w {
                                let idx = pcd.read_unsigned(bits_to_read)? as usize;
                                let pixel = pbe.value[idx];

                                let new_pos =
                                    (cell_y_in_dir + row) * dir_w as usize + cell_x_in_dir + col;
                                *dir_pixels.get_mut(new_pos)
                                    .ok_or(DccError::ArithmeticOverflow)? = pixel;

                                let frame_pos =
                                    (cell_y_offset + row) * fh.width as usize + cell_x_offset + col;
                                *frame_pixels.get_mut(frame_pos)
                                    .ok_or(DccError::ArithmeticOverflow)? = pixel;
                            }
                        }
                    }
                    pb_idx += 1;
                }

                // Update direction cell tracking
                dir_cells[dir_cell] = DirCell {
                    last_w: cell_w as i32,
                    last_h: cell_h as i32,
                    last_x: cell_x_in_dir as i32,
                    last_y: cell_y_in_dir as i32,
                };

                cell_x_offset += cell_w;
            }
            cell_y_offset += cell_h;
        }

        frames.push(DccFrame {
            width: fh.width,
            height: fh.height,
            x_offset: fh.x_offset,
            y_offset: fh.y_offset,
            bottom_up: fh.bottom_up,
            pixels: frame_pixels,
        });
    }

    // Verify sub-stream sizes
    let _ = pcd.bits_read_from(pcd_start); // pcd is shared, hard to verify exactly

    Ok(DccDirection { frames })
}
