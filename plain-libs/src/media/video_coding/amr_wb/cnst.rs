// Adapted from amr-wb 0.4.4 for decoding (see SOURCE.json).
pub(crate) const L_FRAME12K8: usize = 256;
pub(crate) const L_SUBFR16K: usize = 80;
pub(crate) const L_SUBFR: usize = 64;
pub(crate) const NB_SUBFR: usize = 4;
pub(crate) const M: usize = 16;
pub(crate) const M16K: usize = 20;
pub(crate) const PIT_SHARP: i16 = 27853;
pub(crate) const PIT_MIN: i16 = 34;
pub(crate) const PIT_FR2: i16 = 128;
pub(crate) const PIT_FR1_9B: i16 = 160;
pub(crate) const PIT_FR1_8B: i16 = 92;
pub(crate) const PIT_MAX: usize = 231;
pub(crate) const L_INTERPOL: usize = 16 + 1;
pub(crate) const PREEMPH_FAC: i16 = 22282;
pub(crate) const Q_MAX: i16 = 8;
pub(crate) const RANDOM_INITSEED: i16 = 21845;
pub(crate) const L_MEANBUF: usize = 3;
pub(crate) const EHF_MASK: i16 = 0x0008;
pub(crate) const ISF_GAP: i16 = 128;
pub(crate) const NBBITS_7K: i16 = 132;
pub(crate) const NBBITS_9K: i16 = 177;
pub(crate) const NBBITS_12K: i16 = 253;
pub(crate) const NBBITS_14K: i16 = 285;
pub(crate) const NBBITS_16K: i16 = 317;
pub(crate) const NBBITS_18K: i16 = 365;
pub(crate) const NBBITS_20K: i16 = 397;
pub(crate) const NBBITS_24K: i16 = 477;
pub const L_FRAME: usize = 320;
pub const MAX_SERIAL_SIZE: usize = 477;

#[repr(i16)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Mode {
    MD66 = 0,
    MD885,
    MD1265,
    MD1425,
    MD1585,
    MD1825,
    MD1985,
    MD2305,
    MD2385,
}
impl Mode {
    pub const ALL: [Mode; 9] = [
        Mode::MD66,
        Mode::MD885,
        Mode::MD1265,
        Mode::MD1425,
        Mode::MD1585,
        Mode::MD1825,
        Mode::MD1985,
        Mode::MD2305,
        Mode::MD2385,
    ];
    pub fn from_index(n: usize) -> Option<Mode> {
        Self::ALL.get(n).copied()
    }
}
pub const SID_BITS: usize = 35;
#[repr(i16)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum RxFrameType {
    SpeechGood = 0,
    SpeechLost,
    SpeechBad,
    SidFirst,
    SidUpdate,
    SidBad,
    NoData,
}
