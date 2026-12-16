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
mod tables;
pub use cnst::Mode;
pub use decoder::Decoder;

pub(super) static ORDER: [&[i16]; 8] = [
    &tables::REORDERBITS_MR475,
    &tables::REORDERBITS_MR515,
    &tables::REORDERBITS_MR59,
    &tables::REORDERBITS_MR67,
    &tables::REORDERBITS_MR74,
    &tables::REORDERBITS_MR795,
    &tables::REORDERBITS_MR102,
    &tables::REORDERBITS_MR122,
];
