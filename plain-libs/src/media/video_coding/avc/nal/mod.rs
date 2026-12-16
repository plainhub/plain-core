// Adapted from h264r-common 0.2.0 for in-process video conversion (see SOURCE.json).
pub mod annexb;
pub mod avcc;
use crate::media::video_coding::avc::bits::insert_emulation_prevention;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum NalUnitType {
    SliceNonIdr = 1,
    SliceIdr = 5,
    Sps = 7,
    Pps = 8,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NalHeader {
    pub nal_ref_idc: u8,
    pub nal_unit_type: NalUnitType,
}
impl NalHeader {
    #[must_use]
    pub const fn to_byte(self) -> u8 {
        ((self.nal_ref_idc & 0x03) << 5) | (self.nal_unit_type as u8 & 0x1F)
    }
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NalUnit {
    pub header: NalHeader,
    pub rbsp: Vec<u8>,
}
impl NalUnit {
    #[must_use]
    pub fn to_raw_bytes(&self) -> Vec<u8> {
        let escaped = insert_emulation_prevention(&self.rbsp);
        let mut out = Vec::with_capacity(1 + escaped.len());
        out.push(self.header.to_byte());
        out.extend_from_slice(&escaped);
        out
    }
}
