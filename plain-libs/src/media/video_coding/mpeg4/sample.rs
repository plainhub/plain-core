// Adapted from oxideav-mpeg4video 0.1.12 for decoding (see SOURCE.json).
#[inline]
pub(super) fn average2(a: u8, b: u8, rc: u32) -> u8 {
    ((u16::from(a) + u16::from(b) + 1 - rc as u16) >> 1) as u8
}

#[inline]
pub(super) fn average4(a: u8, b: u8, c: u8, d: u8, rc: u32) -> u8 {
    ((u16::from(a) + u16::from(b) + u16::from(c) + u16::from(d) + 2 - rc as u16) >> 2) as u8
}
