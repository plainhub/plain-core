use std::vec;
use std::vec::Vec;
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct YuvFrame {
    pub full_range: bool,
    pub width: usize,
    pub height: usize,
    pub y: Vec<u8>,
    pub u: Vec<u8>,
    pub v: Vec<u8>,
}
impl YuvFrame {
    pub fn black(width: usize, height: usize) -> Self {
        assert!(width % 2 == 0 && height % 2 == 0, "dimensions must be even");
        let cw = width / 2;
        let ch = height / 2;
        Self {
            full_range: false,
            width,
            height,
            y: vec![0; width * height],
            u: vec![128; cw * ch],
            v: vec![128; cw * ch],
        }
    }
    pub fn chroma_width(&self) -> usize {
        self.width / 2
    }
}
