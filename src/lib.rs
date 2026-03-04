#![warn(clippy::all)]

pub(crate) mod bitstream;
pub mod cof;
pub mod dcc;
pub mod error;

pub use cof::{CofFile, CofLayer, Component};
pub use dcc::{DccBuilder, DccDirection, DccFile, DccFrame};
pub use error::{CofError, DccError};
