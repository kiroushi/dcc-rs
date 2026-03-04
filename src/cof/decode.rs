use crate::CofError;
use super::{CofFile, CofLayer, Component};

const HEADER_SIZE: usize = 25;
const UNKNOWN_BODY_SIZE: usize = 3;
const LAYER_SIZE: usize = 9;

pub fn decode(data: &[u8]) -> Result<CofFile, CofError> {
    if data.len() < HEADER_SIZE {
        return Err(CofError::BufferTooSmall {
            needed: HEADER_SIZE,
            available: data.len(),
        });
    }

    let num_layers = data[0];
    let frames_per_direction = data[1];
    let num_directions = data[2];

    // 21 unknown header bytes (bytes 3..24)
    let mut unknown_header = [0u8; 21];
    unknown_header.copy_from_slice(&data[3..24]);

    let speed = data[24];

    let body_start = HEADER_SIZE;
    let layers_start = body_start + UNKNOWN_BODY_SIZE;
    let layers_end = layers_start + (num_layers as usize) * LAYER_SIZE;
    let triggers_end = layers_end + frames_per_direction as usize;
    let priority_size =
        (num_directions as usize) * (frames_per_direction as usize) * (num_layers as usize);
    let total_size = triggers_end + priority_size;

    if data.len() < total_size {
        return Err(CofError::BufferTooSmall {
            needed: total_size,
            available: data.len(),
        });
    }

    let mut unknown_body = [0u8; 3];
    unknown_body.copy_from_slice(&data[body_start..layers_start]);

    // Parse layers
    let mut layers = Vec::with_capacity(num_layers as usize);
    for i in 0..num_layers as usize {
        let off = layers_start + i * LAYER_SIZE;
        let component = Component::try_from(data[off])?;
        let shadow = data[off + 1];
        let selectable = data[off + 2] > 0;
        let transparent = data[off + 3] > 0;
        let draw_effect = data[off + 4];
        let mut weapon_class = [0u8; 4];
        weapon_class.copy_from_slice(&data[off + 5..off + 9]);

        layers.push(CofLayer {
            component,
            shadow,
            selectable,
            transparent,
            draw_effect,
            weapon_class,
        });
    }

    // Trigger bytes
    let triggers = data[layers_end..triggers_end].to_vec();

    // Priority table: [dir][frame][layer_order]
    let mut priority = Vec::with_capacity(num_directions as usize);
    let mut idx = triggers_end;
    for _ in 0..num_directions {
        let mut dir_priority = Vec::with_capacity(frames_per_direction as usize);
        for _ in 0..frames_per_direction {
            let mut frame_priority = Vec::with_capacity(num_layers as usize);
            for _ in 0..num_layers {
                frame_priority.push(data[idx]);
                idx += 1;
            }
            dir_priority.push(frame_priority);
        }
        priority.push(dir_priority);
    }

    Ok(CofFile {
        num_layers,
        frames_per_direction,
        num_directions,
        unknown_header,
        speed,
        unknown_body,
        layers,
        triggers,
        priority,
    })
}
