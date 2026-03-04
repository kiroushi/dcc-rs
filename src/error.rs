use core::fmt;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DccError {
    InvalidSignature(u8),
    InvalidVersion(u8),
    InvalidTag(u32),
    UnsupportedBottomUp,
    UnsupportedOptionalData,
    TooManyDirections(u8),
    TooManyFrames(u32),
    BufferTooSmall { needed: usize, available: usize },
    BitStreamExhausted,
    BitStreamSizeMismatch { stream: &'static str, expected: u32, actual: u32 },
    InvalidPixelValue(u8),
    NoDirections,
    FrameCountMismatch { direction: usize, expected: usize, actual: usize },
    PixelBufferSizeMismatch { direction: usize, frame: usize, expected: usize, actual: usize },
    AllocationTooLarge { requested: usize },
    ArithmeticOverflow,
}

impl fmt::Display for DccError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidSignature(s) => write!(f, "invalid DCC signature: 0x{s:02x}, expected 0x74"),
            Self::InvalidVersion(v) => write!(f, "invalid DCC version: {v}, expected 6"),
            Self::InvalidTag(t) => write!(f, "invalid DCC tag: {t}, expected 1"),
            Self::UnsupportedBottomUp => write!(f, "bottom-up frames are not supported"),
            Self::UnsupportedOptionalData => write!(f, "optional data in DCC frames is not supported"),
            Self::TooManyDirections(n) => write!(f, "too many directions: {n}, max 32"),
            Self::TooManyFrames(n) => write!(f, "too many frames per direction: {n}, max 256"),
            Self::BufferTooSmall { needed, available } => {
                write!(f, "buffer too small: need {needed} bytes, have {available}")
            }
            Self::BitStreamExhausted => write!(f, "bitstream exhausted"),
            Self::BitStreamSizeMismatch { stream, expected, actual } => {
                write!(f, "bitstream size mismatch for {stream}: expected {expected} bits, read {actual}")
            }
            Self::InvalidPixelValue(v) => write!(f, "invalid pixel value: {v}"),
            Self::NoDirections => write!(f, "DCC file has no directions"),
            Self::FrameCountMismatch { direction, expected, actual } => {
                write!(f, "direction {direction} has {actual} frames, expected {expected}")
            }
            Self::PixelBufferSizeMismatch { direction, frame, expected, actual } => {
                write!(f, "dir {direction} frame {frame}: pixel buffer {actual} != {expected}")
            }
            Self::AllocationTooLarge { requested } => {
                write!(f, "allocation too large: {requested} bytes requested")
            }
            Self::ArithmeticOverflow => write!(f, "arithmetic overflow in dimension calculation"),
        }
    }
}

impl std::error::Error for DccError {}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CofError {
    BufferTooSmall { needed: usize, available: usize },
    InvalidComponent(u8),
    TooManyLayers(u8),
    InvalidUnknownHeaderSize(usize),
}

impl fmt::Display for CofError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::BufferTooSmall { needed, available } => {
                write!(f, "buffer too small: need {needed} bytes, have {available}")
            }
            Self::InvalidComponent(c) => write!(f, "invalid component: {c}"),
            Self::TooManyLayers(n) => write!(f, "too many layers: {n}"),
            Self::InvalidUnknownHeaderSize(n) => {
                write!(f, "unknown_header must be 21 bytes, got {n}")
            }
        }
    }
}

impl std::error::Error for CofError {}
