// Adapted from oxideav-mpeg4video 0.1.12 for decoding (see SOURCE.json).
use crate::media::video_coding::mpeg4::bitreader::{BitReader, BitReaderError};
#[derive(Debug, Clone, Copy, PartialEq, Eq)]

pub enum MvMode {
    Direct,
    Forward,
    Backward,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum MotionParseError {
    Truncated,
    InvalidMvData { window: u16 },
    InvalidFcode(u8),
    InvalidFieldPredictionContext,
}
impl core::fmt::Display for MotionParseError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            MotionParseError::Truncated => write!(f, "motion vector field truncated"),
            MotionParseError::InvalidMvData { window } => {
                write!(f, "invalid mv_data prefix (next-13-bits = 0b{window:013b})")
            }
            MotionParseError::InvalidFcode(c) => {
                write!(f, "vop_fcode {c} outside valid range 1..=7")
            }
            MotionParseError::InvalidFieldPredictionContext => {
                write!(
                    f,
                    "field_prediction set in a context §6.2.6/§6.2.6.3 cannot produce"
                )
            }
        }
    }
}
impl std::error::Error for MotionParseError {}
impl From<BitReaderError> for MotionParseError {
    fn from(_: BitReaderError) -> Self {
        MotionParseError::Truncated
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]

pub struct MotionVectorDelta {
    pub dx: i32,
    pub dy: i32,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]

pub struct MotionVector {
    pub x: i32,
    pub y: i32,
}
#[rustfmt::skip]
const MVD_TABLE: &[(u16, u8, i32)] = &[
    (0b0000000000101, 13, -32), // 0000 0000 0010 1 → -16
    (0b0000000000111, 13, -31), // 0000 0000 0011 1 → -15.5
    (0b000000000101,  12, -30), // 0000 0000 0101   → -15
    (0b000000000111,  12, -29), // 0000 0000 0111   → -14.5
    (0b000000001001,  12, -28), // 0000 0000 1001   → -14
    (0b000000001011,  12, -27), // 0000 0000 1011   → -13.5
    (0b000000001101,  12, -26), // 0000 0000 1101   → -13
    (0b000000001111,  12, -25), // 0000 0000 1111   → -12.5
    (0b00000001001,   11, -24), // 0000 0001 001    → -12
    (0b00000001011,   11, -23), // 0000 0001 011    → -11.5
    (0b00000001101,   11, -22), // 0000 0001 101    → -11
    (0b00000001111,   11, -21), // 0000 0001 111    → -10.5
    (0b00000010001,   11, -20), // 0000 0010 001    → -10
    (0b00000010011,   11, -19), // 0000 0010 011    → -9.5
    (0b00000010101,   11, -18), // 0000 0010 101    → -9
    (0b00000010111,   11, -17), // 0000 0010 111    → -8.5
    (0b00000011001,   11, -16), // 0000 0011 001    → -8
    (0b00000011011,   11, -15), // 0000 0011 011    → -7.5
    (0b00000011101,   11, -14), // 0000 0011 101    → -7
    (0b00000011111,   11, -13), // 0000 0011 111    → -6.5
    (0b00000100001,   11, -12), // 0000 0100 001    → -6
    (0b00000100011,   11, -11), // 0000 0100 011    → -5.5
    (0b0000010011,    10, -10), // 0000 0100 11     → -5
    (0b0000010101,    10, -9),  // 0000 0101 01     → -4.5
    (0b0000010111,    10, -8),  // 0000 0101 11     → -4
    (0b00000111,      8,  -7),  // 0000 0111        → -3.5
    (0b00001001,      8,  -6),  // 0000 1001        → -3
    (0b00001011,      8,  -5),  // 0000 1011        → -2.5
    (0b0000111,       7,  -4),  // 0000 111         → -2
    (0b00011,         5,  -3),  // 0001 1           → -1.5
    (0b0011,          4,  -2),  // 0011             → -1
    (0b011,           3,  -1),  // 011              → -0.5
    (0b1,             1,  0),   // 1                → 0
    (0b010,           3,  1),   // 010              → 0.5
    (0b0010,          4,  2),   // 0010             → 1
    (0b00010,         5,  3),   // 0001 0           → 1.5
    (0b0000110,       7,  4),   // 0000 110         → 2
    (0b00001010,      8,  5),   // 0000 1010        → 2.5
    (0b00001000,      8,  6),   // 0000 1000        → 3
    (0b00000110,      8,  7),   // 0000 0110        → 3.5
    (0b0000010110,    10, 8),   // 0000 0101 10     → 4
    (0b0000010100,    10, 9),   // 0000 0101 00     → 4.5
    (0b0000010010,    10, 10),  // 0000 0100 10     → 5
    (0b00000100010,   11, 11),  // 0000 0100 010    → 5.5
    (0b00000100000,   11, 12),  // 0000 0100 000    → 6
    (0b00000011110,   11, 13),  // 0000 0011 110    → 6.5
    (0b00000011100,   11, 14),  // 0000 0011 100    → 7
    (0b00000011010,   11, 15),  // 0000 0011 010    → 7.5
    (0b00000011000,   11, 16),  // 0000 0011 000    → 8
    (0b00000010110,   11, 17),  // 0000 0010 110    → 8.5
    (0b00000010100,   11, 18),  // 0000 0010 100    → 9
    (0b00000010010,   11, 19),  // 0000 0010 010    → 9.5
    (0b00000010000,   11, 20),  // 0000 0010 000    → 10
    (0b00000001110,   11, 21),  // 0000 0001 110    → 10.5
    (0b00000001100,   11, 22),  // 0000 0001 100    → 11
    (0b00000001010,   11, 23),  // 0000 0001 010    → 11.5
    (0b00000001000,   11, 24),  // 0000 0001 000    → 12
    (0b000000001110,  12, 25),  // 0000 0000 1110   → 12.5
    (0b000000001100,  12, 26),  // 0000 0000 1100   → 13
    (0b000000001010,  12, 27),  // 0000 0000 1010   → 13.5
    (0b000000001000,  12, 28),  // 0000 0000 1000   → 14
    (0b000000000110,  12, 29),  // 0000 0000 0110   → 14.5
    (0b000000000100,  12, 30),  // 0000 0000 0100   → 15
    (0b0000000000110, 13, 31),  // 0000 0000 0011 0 → 15.5
    (0b0000000000100, 13, 32),  // 0000 0000 0010 0 → 16 (forbidden when vop_fcode==1)
];
const MVD_MAX_CODE_LEN: usize = 13;
fn decode_mv_data(br: &mut BitReader<'_>) -> Result<i32, MotionParseError> {
    let remaining = br.remaining_bits().min(MVD_MAX_CODE_LEN);
    if remaining == 0 {
        return Err(MotionParseError::Truncated);
    }
    let window = br.next_bits(remaining)? as u16;
    let window_len = remaining as u8;
    for &(code, len, mv_data) in MVD_TABLE {
        if (len as usize) <= remaining {
            let shift = window_len - len;
            if (window >> shift) == code {
                br.skip_bits(len as usize)?;
                return Ok(mv_data);
            }
        }
    }
    Err(MotionParseError::InvalidMvData { window })
}
fn reconstruct_component(mv_data: i32, residual: i32, f: i32) -> i32 {
    if f == 1 || mv_data == 0 {
        mv_data
    } else {
        let magnitude = (mv_data.abs() - 1) * f + residual + 1;
        if mv_data < 0 { -magnitude } else { magnitude }
    }
}
fn fcode_bounds(vop_fcode: u8) -> Result<(i32, i32, i32, i32), MotionParseError> {
    if !(1..=7).contains(&vop_fcode) {
        return Err(MotionParseError::InvalidFcode(vop_fcode));
    }
    let r_size = i32::from(vop_fcode) - 1;
    let f = 1i32 << r_size;
    let high = 32 * f - 1;
    let low = -32 * f;
    let range = 64 * f;
    Ok((f, low, high, range))
}

pub fn decode_motion_vector_delta(
    br: &mut BitReader<'_>,
    mode: MvMode,
    vop_fcode: u8,
) -> Result<MotionVectorDelta, MotionParseError> {
    let (f, _low, _high, _range) = fcode_bounds(vop_fcode)?;
    let f = if mode == MvMode::Direct { 1 } else { f };
    let reads_residual = f != 1;
    let h_data = decode_mv_data(br)?;
    let h_residual = if reads_residual && h_data != 0 {
        br.read_bits(r_size_bits(vop_fcode))? as i32
    } else {
        0
    };
    let v_data = decode_mv_data(br)?;
    let v_residual = if reads_residual && v_data != 0 {
        br.read_bits(r_size_bits(vop_fcode))? as i32
    } else {
        0
    };
    Ok(MotionVectorDelta {
        dx: reconstruct_component(h_data, h_residual, f),
        dy: reconstruct_component(v_data, v_residual, f),
    })
}
fn r_size_bits(vop_fcode: u8) -> usize {
    usize::from(vop_fcode.saturating_sub(1))
}

pub fn reconstruct_motion_vector(
    delta: MotionVectorDelta,
    px: i32,
    py: i32,
    vop_fcode: u8,
) -> Result<MotionVector, MotionParseError> {
    let (_f, low, high, range) = fcode_bounds(vop_fcode)?;
    Ok(MotionVector {
        x: wrap_component(px + delta.dx, low, high, range),
        y: wrap_component(py + delta.dy, low, high, range),
    })
}
fn wrap_component(mut value: i32, low: i32, high: i32, range: i32) -> i32 {
    if value < low {
        value += range;
    }
    if value > high {
        value -= range;
    }
    value
}
fn median3(a: i32, b: i32, c: i32) -> i32 {
    a.max(b).min(a.min(b).max(c))
}
fn resolve_candidates(candidates: [Option<MotionVector>; 3]) -> [MotionVector; 3] {
    let zero = MotionVector { x: 0, y: 0 };
    let valid_count = candidates.iter().filter(|c| c.is_some()).count();
    match valid_count {
        0 => [zero, zero, zero],
        1 => {
            let only = candidates
                .iter()
                .find_map(|c| *c)
                .expect("valid_count == 1 implies a Some");
            [only, only, only]
        }
        _ => [
            candidates[0].unwrap_or(zero),
            candidates[1].unwrap_or(zero),
            candidates[2].unwrap_or(zero),
        ],
    }
}

pub fn predict_motion_vector(candidates: [Option<MotionVector>; 3]) -> MotionVector {
    let [mv1, mv2, mv3] = resolve_candidates(candidates);
    MotionVector {
        x: median3(mv1.x, mv2.x, mv3.x),
        y: median3(mv1.y, mv2.y, mv3.y),
    }
}
const fn div2_round(x: i32) -> i32 {
    (x >> 1) | (x & 1)
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]

pub enum FieldPredCandidate {
    Frame(MotionVector),
    Field {
        top: MotionVector,
        bottom: MotionVector,
    },
    Invalid,
}
impl FieldPredCandidate {
    fn to_candidate_vector(self) -> Option<MotionVector> {
        match self {
            FieldPredCandidate::Frame(mv) => Some(mv),
            FieldPredCandidate::Field { top, bottom } => Some(MotionVector {
                x: div2_round(top.x + bottom.x),
                y: div2_round(top.y + bottom.y),
            }),
            FieldPredCandidate::Invalid => None,
        }
    }
}

pub fn predict_field_motion_vector(candidates: [FieldPredCandidate; 3]) -> MotionVector {
    let mapped = [
        candidates[0].to_candidate_vector(),
        candidates[1].to_candidate_vector(),
        candidates[2].to_candidate_vector(),
    ];
    predict_motion_vector(mapped)
}

pub const AMV_PIXEL_COUNT: usize = 256;
fn rdiv_away(num: i64, denom: i64) -> i64 {
    debug_assert!(denom > 0);
    let half = denom / 2;
    if num >= 0 {
        (num + half) / denom
    } else {
        -((-num + half) / denom)
    }
}

pub fn averaged_motion_vector(
    pel_mvs_x: &[i64; AMV_PIXEL_COUNT],
    pel_mvs_y: &[i64; AMV_PIXEL_COUNT],
    pel_denominator: u32,
    quarter_sample: bool,
    vop_fcode: u8,
) -> Result<MotionVector, MotionParseError> {
    let (_f, low, high, _range) = fcode_bounds(vop_fcode)?;
    if pel_denominator == 0 {
        return Err(MotionParseError::Truncated);
    }
    let nb = AMV_PIXEL_COUNT as i64;
    let out_unit: i64 = if quarter_sample { 4 } else { 2 };
    let denom_out: i64 = nb * i64::from(pel_denominator);
    let sum_x: i64 = pel_mvs_x.iter().copied().sum();
    let sum_y: i64 = pel_mvs_y.iter().copied().sum();
    let mut amv_x = rdiv_away(out_unit * sum_x, denom_out);
    let mut amv_y = rdiv_away(out_unit * sum_y, denom_out);
    let low = i64::from(low);
    let high = i64::from(high);
    amv_x = amv_x.clamp(low, high);
    amv_y = amv_y.clamp(low, high);
    Ok(MotionVector {
        x: amv_x as i32,
        y: amv_y as i32,
    })
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]

pub enum DirectCoLocatedMv {
    Mv(MotionVector),
    TransparentOrAbsent,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum DirectMvError {
    InvalidTrd(i32),
    TrbOutOfRange { trb: i32, trd: i32 },
}
impl core::fmt::Display for DirectMvError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            DirectMvError::InvalidTrd(v) => write!(
                f,
                "direct-mode TRD must be positive (§7.6.7), got TRD = {v}"
            ),
            DirectMvError::TrbOutOfRange { trb, trd } => write!(
                f,
                "direct-mode TRB must satisfy 0 <= TRB <= TRD, got TRB = {trb}, TRD = {trd}"
            ),
        }
    }
}
impl std::error::Error for DirectMvError {}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]

pub struct DirectModeMv {
    pub forward: MotionVector,
    pub backward: MotionVector,
}

pub fn direct_mode_motion_vector(
    co_located: DirectCoLocatedMv,
    mvd: MotionVectorDelta,
    trb: i32,
    trd: i32,
) -> Result<DirectModeMv, DirectMvError> {
    if trd <= 0 {
        return Err(DirectMvError::InvalidTrd(trd));
    }
    if trb < 0 || trb > trd {
        return Err(DirectMvError::TrbOutOfRange { trb, trd });
    }
    let mv = match co_located {
        DirectCoLocatedMv::Mv(v) => v,
        DirectCoLocatedMv::TransparentOrAbsent => MotionVector { x: 0, y: 0 },
    };
    let trb_i = i64::from(trb);
    let trd_i = i64::from(trd);
    let mvx = i64::from(mv.x);
    let mvy = i64::from(mv.y);
    let mvdx = i64::from(mvd.dx);
    let mvdy = i64::from(mvd.dy);
    let mvfx = (trb_i * mvx) / trd_i + mvdx;
    let mvfy = (trb_i * mvy) / trd_i + mvdy;
    let mvbx = if mvdx == 0 {
        ((trb_i - trd_i) * mvx) / trd_i
    } else {
        mvfx - mvx
    };
    let mvby = if mvdy == 0 {
        ((trb_i - trd_i) * mvy) / trd_i
    } else {
        mvfy - mvy
    };
    Ok(DirectModeMv {
        forward: MotionVector {
            x: mvfx as i32,
            y: mvfy as i32,
        },
        backward: MotionVector {
            x: mvbx as i32,
            y: mvby as i32,
        },
    })
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]

pub struct FieldMvPair {
    pub top: MotionVectorDelta,
    pub bottom: MotionVectorDelta,
}

pub fn decode_field_motion_vector_pair(
    br: &mut BitReader<'_>,
    mode: MvMode,
    vop_fcode: u8,
) -> Result<FieldMvPair, MotionParseError> {
    if mode == MvMode::Direct {
        return Err(MotionParseError::InvalidFieldPredictionContext);
    }
    let top = decode_motion_vector_delta(br, mode, vop_fcode)?;
    let bottom = decode_motion_vector_delta(br, mode, vop_fcode)?;
    Ok(FieldMvPair { top, bottom })
}
