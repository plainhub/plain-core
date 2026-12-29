use std::borrow::Cow;
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NalUnitType {
    NonIdrSlice,
    IdrSlice,
    Sei,
    Sps,
    Pps,
    AccessUnitDelimiter,
    Other(u8),
}
impl NalUnitType {
    pub fn from_id(v: u8) -> Self {
        match v & 0x1f {
            1 => NalUnitType::NonIdrSlice,
            5 => NalUnitType::IdrSlice,
            6 => NalUnitType::Sei,
            7 => NalUnitType::Sps,
            8 => NalUnitType::Pps,
            9 => NalUnitType::AccessUnitDelimiter,
            other => NalUnitType::Other(other),
        }
    }
}

pub fn emulation_unprevent(ebsp: &[u8]) -> Cow<'_, [u8]> {
    let mut start = 0;
    let mut out = Vec::new();
    for i in crate::memchr::memmem::find_iter(ebsp, &[0, 0, 3]) {
        if matches!(ebsp.get(i + 3), Some(0..=3)) {
            out.extend_from_slice(&ebsp[start..i + 2]);
            start = i + 3;
        }
    }
    if start == 0 {
        return Cow::Borrowed(ebsp);
    }
    out.extend_from_slice(&ebsp[start..]);
    Cow::Owned(out)
}

#[cfg(test)]
#[path = "../../../../tests/plain-libs/unit/h264/common/nal.rs"]
mod tests;
