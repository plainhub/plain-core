// Adapted from amr-wb 0.4.4 for decoding (see SOURCE.json).
use crate::media::video_coding::amr_wb::{MAX_SERIAL_SIZE, Mode, RxFrameType, SID_BITS, tables};
const FT_SID: u8 = 9;
const FT_SPEECH_LOST: u8 = 14;
const FT_NO_DATA: u8 = 15;
const SID_FRAME_BITS: usize = SID_BITS + 1 + 4;
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Frame {
    pub frame_type: RxFrameType,
    pub mode: Mode,
    pub bits: [i16; MAX_SERIAL_SIZE],
}
impl Frame {
    pub fn no_data() -> Self {
        Self {
            frame_type: RxFrameType::NoData,
            mode: Mode::MD66,
            bits: [0; MAX_SERIAL_SIZE],
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    Truncated,
    UnsupportedFrameType(u8),
}
impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::Truncated => f.write_str("data ends inside a header or frame"),
            Error::UnsupportedFrameType(ft) => write!(f, "unsupported AMR-WB frame type {ft}"),
        }
    }
}
impl std::error::Error for Error {}
pub fn read_storage(data: &[u8]) -> impl Iterator<Item = Result<Frame, Error>> + '_ {
    let mut r = BitReader { data, pos: 0 };
    let mut done = false;
    std::iter::from_fn(move || {
        if done || r.remaining() == 0 {
            return None;
        }
        let h = r.get(8);
        let ft = (h >> 3) as u8 & 15;
        let res = match frame_bits(ft) {
            Some(n) if r.remaining() < n => Err(Error::Truncated),
            Some(_) => Ok(read_frame(&mut r, ft, h & 4 != 0)),
            None => Err(Error::UnsupportedFrameType(ft)),
        };
        r.align();
        done = matches!(res, Err(Error::Truncated)) || frame_bits(ft).is_none();
        Some(res)
    })
}
fn frame_bits(ft: u8) -> Option<usize> {
    match ft {
        0..=8 => Some(SORT[ft as usize].len()),
        FT_SID => Some(SID_FRAME_BITS),
        FT_SPEECH_LOST | FT_NO_DATA => Some(0),
        _ => None,
    }
}
fn read_frame(r: &mut BitReader, ft: u8, q: bool) -> Frame {
    let mut f = Frame::no_data();
    match ft {
        0..=8 => {
            for &i in SORT[ft as usize] {
                f.bits[i as usize] = r.get(1) as i16;
            }
            f.mode = Mode::ALL[ft as usize];
            f.frame_type = if q {
                RxFrameType::SpeechGood
            } else {
                RxFrameType::SpeechBad
            };
        }
        FT_SID => {
            for b in &mut f.bits[..SID_BITS] {
                *b = r.get(1) as i16;
            }
            let sti = r.get(1);
            let mi = r.get(4);
            f.mode = Mode::from_index(mi as usize).unwrap_or(Mode::MD66);
            f.frame_type = match (q, sti) {
                (false, _) => RxFrameType::SidBad,
                (true, 0) => RxFrameType::SidFirst,
                (true, _) => RxFrameType::SidUpdate,
            };
        }
        FT_SPEECH_LOST => f.frame_type = RxFrameType::SpeechLost,
        FT_NO_DATA => {}
        _ => unreachable!("frame type {ft} is rejected before reading"),
    }
    f
}
#[derive(Clone)]
struct BitReader<'a> {
    data: &'a [u8],
    pos: usize,
}
impl BitReader<'_> {
    fn remaining(&self) -> usize {
        self.data.len() * 8 - self.pos
    }
    fn get(&mut self, n: usize) -> u32 {
        let mut v = 0;
        for _ in 0..n {
            let bit = self.data[self.pos / 8] >> (7 - self.pos % 8) & 1;
            v = v << 1 | u32::from(bit);
            self.pos += 1;
        }
        v
    }
    fn align(&mut self) {
        self.pos = self.pos.next_multiple_of(8);
    }
}
static SORT: [&[i16]; 9] = [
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
