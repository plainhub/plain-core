// Adapted from amr-wb 0.4.4 for decoding (see SOURCE.json).
mod basic_op;
mod bits;
mod cnst;
mod decoder;
mod dtx;
mod excitation;
mod gains;
mod lpc;
pub mod rfc4867;
mod synthesis;
mod tables;
pub use cnst::{MAX_SERIAL_SIZE, Mode, RxFrameType, SID_BITS};
pub use decoder::Decoder;
