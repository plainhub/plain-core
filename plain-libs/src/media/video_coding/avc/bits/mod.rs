// Adapted from h264r-common 0.2.0 for in-process video conversion (see SOURCE.json).
pub mod rbsp;
pub mod writer;
pub use rbsp::insert_emulation_prevention;
pub use writer::BitWriter;
