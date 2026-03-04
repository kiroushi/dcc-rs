use crate::CofError;
use super::CofFile;

pub fn encode(cof: &CofFile) -> Result<Vec<u8>, CofError> {
    // Validate internal consistency
    if cof.layers.len() != cof.num_layers as usize {
        return Err(CofError::TooManyLayers(cof.layers.len() as u8));
    }
    if cof.triggers.len() != cof.frames_per_direction as usize {
        return Err(CofError::BufferTooSmall {
            needed: cof.frames_per_direction as usize,
            available: cof.triggers.len(),
        });
    }

    let num_layers = cof.num_layers as usize;
    let frames = cof.frames_per_direction as usize;
    let dirs = cof.num_directions as usize;
    let priority_size = dirs * frames * num_layers;
    let total_size = 25 + 3 + num_layers * 9 + frames + priority_size;

    let mut buf = Vec::with_capacity(total_size);

    // Header
    buf.push(cof.num_layers);
    buf.push(cof.frames_per_direction);
    buf.push(cof.num_directions);
    buf.extend_from_slice(&cof.unknown_header);
    buf.push(cof.speed);

    // Unknown body bytes
    buf.extend_from_slice(&cof.unknown_body);

    // Layers
    for layer in &cof.layers {
        buf.push(layer.component as u8);
        buf.push(layer.shadow);
        buf.push(if layer.selectable { 1 } else { 0 });
        buf.push(if layer.transparent { 1 } else { 0 });
        buf.push(layer.draw_effect);
        buf.extend_from_slice(&layer.weapon_class);
    }

    // Triggers
    buf.extend_from_slice(&cof.triggers);

    // Priority table
    for dir in &cof.priority {
        for frame in dir {
            buf.extend_from_slice(frame);
        }
    }

    Ok(buf)
}
