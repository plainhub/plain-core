// Adapted from rust_h265 0.4.1 for in-process video conversion (see SOURCE.json).
use crate::media::video_coding::hevc::bitstream::BitstreamReader;
use crate::media::video_coding::hevc::error::DecodeError;
#[rustfmt::skip]
const DEFAULT_SCALING_LIST_INTRA: [u8; 64] = [
    16, 16, 16, 16, 17, 18, 21, 24,
    16, 16, 16, 16, 17, 19, 22, 25,
    16, 16, 17, 18, 20, 22, 25, 29,
    16, 16, 18, 21, 24, 27, 31, 36,
    17, 17, 20, 24, 30, 35, 41, 47,
    18, 19, 22, 27, 35, 44, 54, 65,
    21, 22, 25, 31, 41, 54, 70, 88,
    24, 25, 29, 36, 47, 65, 88, 115,
];
#[rustfmt::skip]
const DEFAULT_SCALING_LIST_INTER: [u8; 64] = [
    16, 16, 16, 16, 17, 18, 20, 24,
    16, 16, 16, 17, 18, 20, 24, 25,
    16, 16, 17, 18, 20, 24, 25, 28,
    16, 17, 18, 20, 24, 25, 28, 33,
    17, 18, 20, 24, 25, 28, 33, 41,
    18, 20, 24, 25, 28, 33, 41, 54,
    20, 24, 25, 28, 33, 41, 54, 71,
    24, 25, 28, 33, 41, 54, 71, 91,
];
#[rustfmt::skip]
const DIAG_SCAN_4X4_X: [usize; 16] = [
    0, 0, 1, 0, 1, 2, 0, 1, 2, 3, 1, 2, 3, 2, 3, 3,
];
#[rustfmt::skip]
const DIAG_SCAN_4X4_Y: [usize; 16] = [
    0, 1, 0, 2, 1, 0, 3, 2, 1, 0, 3, 2, 1, 3, 2, 3,
];
#[rustfmt::skip]
const DIAG_SCAN_8X8_X: [usize; 64] = [
    0, 0, 1, 0, 1, 2, 0, 1, 2, 3, 0, 1, 2, 3, 4, 0,
    1, 2, 3, 4, 5, 0, 1, 2, 3, 4, 5, 6, 0, 1, 2, 3,
    4, 5, 6, 7, 1, 2, 3, 4, 5, 6, 7, 2, 3, 4, 5, 6,
    7, 3, 4, 5, 6, 7, 4, 5, 6, 7, 5, 6, 7, 6, 7, 7,
];
#[rustfmt::skip]
const DIAG_SCAN_8X8_Y: [usize; 64] = [
    0, 1, 0, 2, 1, 0, 3, 2, 1, 0, 4, 3, 2, 1, 0, 5,
    4, 3, 2, 1, 0, 6, 5, 4, 3, 2, 1, 0, 7, 6, 5, 4,
    3, 2, 1, 0, 7, 6, 5, 4, 3, 2, 1, 7, 6, 5, 4, 3,
    2, 7, 6, 5, 4, 3, 7, 6, 5, 4, 7, 6, 5, 7, 6, 7,
];
#[derive(Debug, Clone)]
pub struct ScalingList {
    pub sl: [[[u8; 64]; 6]; 4],
    pub sl_dc: [[u8; 6]; 2],
}
impl ScalingList {
    pub fn default_scaling_list() -> Self {
        let mut sl = [[[0u8; 64]; 6]; 4];
        let sl_dc = [[16u8; 6]; 2];
        for matrix in sl[0].iter_mut() {
            for entry in matrix.iter_mut().take(16) {
                *entry = 16;
            }
        }
        for size_group in sl[1..4].iter_mut() {
            for (matrix_id, matrix) in size_group.iter_mut().enumerate() {
                *matrix = if matrix_id < 3 {
                    DEFAULT_SCALING_LIST_INTRA
                } else {
                    DEFAULT_SCALING_LIST_INTER
                };
            }
        }
        ScalingList { sl, sl_dc }
    }
}
pub fn parse_scaling_list_data(
    r: &mut BitstreamReader,
    sl: &mut ScalingList,
) -> Result<(), DecodeError> {
    for size_id in 0u8..4 {
        let step = if size_id == 3 { 3 } else { 1 };
        let mut matrix_id = 0usize;
        while matrix_id < 6 {
            let scaling_list_pred_mode_flag = r.read_bit()? == 1;
            if !scaling_list_pred_mode_flag {
                let delta = r.read_ue()? as usize;
                if delta != 0 {
                    let actual_delta = delta * step;
                    if matrix_id < actual_delta {
                        return Err(DecodeError::InvalidSyntax(
                            "invalid delta in scaling list data",
                        ));
                    }
                    let src_matrix = matrix_id - actual_delta;
                    let num = if size_id > 0 { 64 } else { 16 };
                    let src = sl.sl[size_id as usize][src_matrix];
                    sl.sl[size_id as usize][matrix_id][..num].copy_from_slice(&src[..num]);
                    if size_id > 1 {
                        sl.sl_dc[(size_id - 2) as usize][matrix_id] =
                            sl.sl_dc[(size_id - 2) as usize][src_matrix];
                    }
                }
            } else {
                let mut next_coef: i32 = 8;
                let coef_num = 64usize.min(1usize << (4 + (size_id as usize * 2)));
                if size_id > 1 {
                    let scaling_list_dc_coef_minus8 = r.read_se()?;
                    if !(-7..=247).contains(&scaling_list_dc_coef_minus8) {
                        return Err(DecodeError::InvalidSyntax(
                            "scaling_list_dc_coef_minus8 out of range",
                        ));
                    }
                    let dc_val = (scaling_list_dc_coef_minus8 + 8) as u8;
                    sl.sl_dc[(size_id - 2) as usize][matrix_id] = dc_val;
                    next_coef = dc_val as i32;
                }
                for i in 0..coef_num {
                    let pos = if size_id == 0 {
                        4 * DIAG_SCAN_4X4_Y[i] + DIAG_SCAN_4X4_X[i]
                    } else {
                        8 * DIAG_SCAN_8X8_Y[i] + DIAG_SCAN_8X8_X[i]
                    };
                    let scaling_list_delta_coef = r.read_se()?;
                    let delta = scaling_list_delta_coef.clamp(-128, 127);
                    next_coef = (next_coef + delta + 256).rem_euclid(256);
                    sl.sl[size_id as usize][matrix_id][pos] = next_coef as u8;
                }
            }
            matrix_id += step;
        }
    }
    Ok(())
}
