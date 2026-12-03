//! Inverse transforms (clause 8.6.4).
mod dct;
pub use dct::{inverse_transform, transform_skip};

mod dequant;
pub use dequant::scale;

#[cfg(test)]
mod extent;

#[cfg(test)]
#[path = "../../../tests/unit/src/hevc/transform/mod.rs"]
mod tests;
