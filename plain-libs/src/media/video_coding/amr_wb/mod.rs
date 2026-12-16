// Adapted from amr-wb 0.4.4 for decoding (see SOURCE.json).
mod basic_op;
mod bits;
mod cnst;
mod decoder;
mod dtx;
mod excitation;
mod gains;
mod lpc;
mod synthesis;
mod tables;
pub use cnst::Mode;
pub use decoder::Decoder;

pub(super) static ORDER: [&[i16]; 9] = [
    &tables::SORT_660,
    &tables::SORT_885,
    &tables::SORT_1265,
    &tables::SORT_1425,
    &tables::SORT_1585,
    &tables::SORT_1825,
    &tables::SORT_1985,
    &tables::SORT_2305,
    &tables::SORT_2385,
];
