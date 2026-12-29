pub fn knob(name: &str) -> Option<std::string::String> {
    std::env::var(name).ok()
}
pub mod bit_reader;
pub mod cabac_tables;
pub mod cavlc;
pub mod deblock;
pub mod inter;
pub mod nal;
pub mod predict;
pub mod once {
    pub use std::sync::OnceLock;
}

pub mod transform;
pub mod types;
pub use bit_reader::BitReader;
pub use nal::NalUnitType;
pub use types::YuvFrame;
