// Adapted from amr-nb 0.2.4 for decoding (see SOURCE.json).
mod basic_op;
mod cnst;
mod decoder;
mod dtx;
mod excitation;
mod gains;
mod lpc;
mod math;
mod post;
pub mod rfc4867;
mod tables;
pub use cnst::{Mode, SID_BITS};
pub use decoder::{Decoder, MAX_SERIAL_SIZE, RxFrameType};
