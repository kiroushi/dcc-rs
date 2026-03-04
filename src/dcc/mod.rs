mod cells;
mod decode;
mod encode;

pub use decode::decode;
pub use encode::encode;

/// A decoded DCC file containing one or more directions.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DccFile {
    pub version: u8,
    pub directions: Vec<DccDirection>,
}

/// A single direction within a DCC file, containing one or more frames.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DccDirection {
    pub frames: Vec<DccFrame>,
}

/// A single frame of animation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DccFrame {
    /// Frame width in pixels.
    pub width: u32,
    /// Frame height in pixels.
    pub height: u32,
    /// Horizontal offset from the base point.
    pub x_offset: i32,
    /// Vertical offset from the base point (bottom of sprite).
    pub y_offset: i32,
    /// If true, scanlines are bottom-to-top.
    pub bottom_up: bool,
    /// Pixel data: `width * height` bytes, row-major, top-to-bottom.
    /// Each byte is a palette index (0 = transparent).
    pub pixels: Vec<u8>,
}

impl DccFile {
    /// Decode a DCC file from bytes.
    #[must_use = "decoding result should be used"]
    pub fn load(data: &[u8]) -> Result<Self, crate::DccError> {
        decode(data)
    }

    /// Encode this DCC file to bytes.
    #[must_use = "encoding result should be used"]
    pub fn save(&self) -> Result<Vec<u8>, crate::DccError> {
        encode(self)
    }

    /// Create a new builder for constructing a DCC file.
    pub fn builder() -> DccBuilder {
        DccBuilder::new()
    }
}

/// Builder for constructing DCC files programmatically.
pub struct DccBuilder {
    directions: Vec<DccDirection>,
}

impl DccBuilder {
    pub fn new() -> Self {
        Self { directions: Vec::new() }
    }

    /// Add a direction with the given frames.
    pub fn direction(mut self, frames: Vec<DccFrame>) -> Self {
        self.directions.push(DccDirection { frames });
        self
    }

    /// Build the DCC file, validating constraints.
    pub fn build(self) -> Result<DccFile, crate::DccError> {
        if self.directions.len() > 32 {
            return Err(crate::DccError::TooManyDirections(self.directions.len() as u8));
        }
        if self.directions.is_empty() {
            return Err(crate::DccError::NoDirections);
        }
        let frames_per_dir = self.directions[0].frames.len();
        if frames_per_dir > 256 {
            return Err(crate::DccError::TooManyFrames(frames_per_dir as u32));
        }
        for (i, dir) in self.directions.iter().enumerate() {
            if dir.frames.len() != frames_per_dir {
                return Err(crate::DccError::FrameCountMismatch {
                    direction: i,
                    expected: frames_per_dir,
                    actual: dir.frames.len(),
                });
            }
            for (j, f) in dir.frames.iter().enumerate() {
                let expected = f.width.checked_mul(f.height)
                    .ok_or(crate::DccError::ArithmeticOverflow)? as usize;
                if f.pixels.len() != expected {
                    return Err(crate::DccError::PixelBufferSizeMismatch {
                        direction: i,
                        frame: j,
                        expected,
                        actual: f.pixels.len(),
                    });
                }
            }
        }
        Ok(DccFile { version: 6, directions: self.directions })
    }
}

impl Default for DccBuilder {
    fn default() -> Self { Self::new() }
}

impl DccFrame {
    /// Create a new frame with the given dimensions, offset, and pixel data.
    ///
    /// Returns an error if `pixels.len() != width * height` or dimensions overflow.
    pub fn new(width: u32, height: u32, x_offset: i32, y_offset: i32, pixels: Vec<u8>) -> Result<Self, crate::DccError> {
        let expected = width.checked_mul(height)
            .ok_or(crate::DccError::ArithmeticOverflow)? as usize;
        if pixels.len() != expected {
            return Err(crate::DccError::PixelBufferSizeMismatch {
                direction: 0,
                frame: 0,
                expected,
                actual: pixels.len(),
            });
        }
        Ok(Self { width, height, x_offset, y_offset, bottom_up: false, pixels })
    }
}
