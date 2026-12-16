// Adapted from amr-nb 0.2.4 for decoding (see SOURCE.json).
pub(crate) const M: usize = 10;
pub(crate) const MP1: usize = M + 1;
pub const L_FRAME: usize = 160;
pub(crate) const L_SUBFR: usize = 40;
pub(crate) const PIT_MAX: usize = 143;
pub(crate) const L_INTERPOL: usize = 11;

#[repr(i32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Mode {
    MR475 = 0,
    MR515,
    MR59,
    MR67,
    MR74,
    MR795,
    MR102,
    MR122,
}
impl Mode {
    pub const ALL: [Mode; 8] = [
        Mode::MR475,
        Mode::MR515,
        Mode::MR59,
        Mode::MR67,
        Mode::MR74,
        Mode::MR795,
        Mode::MR102,
        Mode::MR122,
    ];
}
pub const SID_BITS: usize = 35;

#[repr(i32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum CodecMode {
    MR475 = 0,
    MR515,
    MR59,
    MR67,
    MR74,
    MR795,
    MR102,
    MR122,
    MRDTX,
}
impl CodecMode {
    pub(crate) const ALL: [CodecMode; 9] = [
        CodecMode::MR475,
        CodecMode::MR515,
        CodecMode::MR59,
        CodecMode::MR67,
        CodecMode::MR74,
        CodecMode::MR795,
        CodecMode::MR102,
        CodecMode::MR122,
        CodecMode::MRDTX,
    ];
}
impl From<Mode> for CodecMode {
    fn from(m: Mode) -> Self {
        CodecMode::ALL[m as usize]
    }
}
