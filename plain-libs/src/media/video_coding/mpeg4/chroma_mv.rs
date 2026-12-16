// Adapted from oxideav-mpeg4video 0.1.12 for decoding (see SOURCE.json).
use crate::media::video_coding::mpeg4::motion::MotionVector;

pub const TABLE_7_13: [u8; 4] = [0, 1, 1, 1];

pub const TABLE_7_12: [u8; 8] = [0, 0, 1, 1, 1, 1, 1, 2];

pub const TABLE_7_11: [u8; 12] = [0, 0, 0, 1, 1, 1, 1, 1, 1, 1, 2, 2];

pub const TABLE_7_10: [u8; 16] = [0, 0, 0, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 2, 2];
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum ChromaMvError {
    InvalidBlockCount(usize),
}
impl core::fmt::Display for ChromaMvError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            ChromaMvError::InvalidBlockCount(k) => write!(
                f,
                "chroma-MV derivation requires K in 1..=4 luminance blocks (§7.6.5); got K = {k}"
            ),
        }
    }
}
impl std::error::Error for ChromaMvError {}
#[inline]
fn reduce_component_half_pel(sum: i32, k: usize) -> i32 {
    let four_k = 4 * (k as i32);
    let whole_pels = sum.div_euclid(four_k);
    let table_index = sum.rem_euclid(four_k) as usize;
    2 * whole_pels + i32::from(lookup_table(k, table_index))
}
#[inline]
fn lookup_table(k: usize, index: usize) -> u8 {
    match k {
        1 => TABLE_7_13[index],
        2 => TABLE_7_12[index],
        3 => TABLE_7_11[index],
        4 => TABLE_7_10[index],
        _ => 0, // Unreachable — `chroma_mv_from_luma_blocks` validates K first.
    }
}

pub fn chroma_mv_from_luma_blocks(
    luma_mvs: &[MotionVector],
) -> Result<MotionVector, ChromaMvError> {
    let k = luma_mvs.len();
    if !(1..=4).contains(&k) {
        return Err(ChromaMvError::InvalidBlockCount(k));
    }
    let sum_x: i32 = luma_mvs.iter().map(|m| m.x).sum();
    let sum_y: i32 = luma_mvs.iter().map(|m| m.y).sum();
    Ok(MotionVector {
        x: reduce_component_half_pel(sum_x, k),
        y: reduce_component_half_pel(sum_y, k),
    })
}

pub fn chroma_mv_from_luma_blocks_qpel(
    luma_mvs: &[MotionVector],
) -> Result<MotionVector, ChromaMvError> {
    let k = luma_mvs.len();
    if !(1..=4).contains(&k) {
        return Err(ChromaMvError::InvalidBlockCount(k));
    }
    let sum_x: i32 = luma_mvs.iter().map(|m| m.x / 2).sum();
    let sum_y: i32 = luma_mvs.iter().map(|m| m.y / 2).sum();
    Ok(MotionVector {
        x: reduce_component_half_pel(sum_x, k),
        y: reduce_component_half_pel(sum_y, k),
    })
}
