mod decode;
mod encode;

pub use decode::decode;
pub use encode::encode;

/// A decoded COF (Composite Object File).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CofFile {
    pub num_layers: u8,
    pub frames_per_direction: u8,
    pub num_directions: u8,
    /// 21 bytes of unknown header data (includes version byte at index 0).
    pub unknown_header: [u8; 21],
    pub speed: u8,
    /// 3 bytes of unknown body data.
    pub unknown_body: [u8; 3],
    pub layers: Vec<CofLayer>,
    /// One trigger/event byte per frame.
    pub triggers: Vec<u8>,
    /// Priority table: `[dir][frame][layer_order]` = component code.
    pub priority: Vec<Vec<Vec<u8>>>,
}

/// A single layer within a COF file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CofLayer {
    pub component: Component,
    pub shadow: u8,
    pub selectable: bool,
    pub transparent: bool,
    pub draw_effect: u8,
    pub weapon_class: [u8; 4],
}

/// Composite object component type.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum Component {
    Head = 0,
    Torso = 1,
    Legs = 2,
    RightArm = 3,
    LeftArm = 4,
    RightHand = 5,
    LeftHand = 6,
    Shield = 7,
    Special1 = 8,
    Special2 = 9,
    Special3 = 10,
    Special4 = 11,
    Special5 = 12,
    Special6 = 13,
    Special7 = 14,
    Special8 = 15,
}

impl TryFrom<u8> for Component {
    type Error = crate::CofError;

    fn try_from(value: u8) -> Result<Self, Self::Error> {
        match value {
            0 => Ok(Self::Head),
            1 => Ok(Self::Torso),
            2 => Ok(Self::Legs),
            3 => Ok(Self::RightArm),
            4 => Ok(Self::LeftArm),
            5 => Ok(Self::RightHand),
            6 => Ok(Self::LeftHand),
            7 => Ok(Self::Shield),
            8 => Ok(Self::Special1),
            9 => Ok(Self::Special2),
            10 => Ok(Self::Special3),
            11 => Ok(Self::Special4),
            12 => Ok(Self::Special5),
            13 => Ok(Self::Special6),
            14 => Ok(Self::Special7),
            15 => Ok(Self::Special8),
            _ => Err(crate::CofError::InvalidComponent(value)),
        }
    }
}

impl CofFile {
    /// Decode a COF file from bytes.
    #[must_use = "decoding result should be used"]
    pub fn load(data: &[u8]) -> Result<Self, crate::CofError> {
        decode(data)
    }

    /// Encode this COF file to bytes.
    #[must_use = "encoding result should be used"]
    pub fn save(&self) -> Result<Vec<u8>, crate::CofError> {
        encode(self)
    }
}
