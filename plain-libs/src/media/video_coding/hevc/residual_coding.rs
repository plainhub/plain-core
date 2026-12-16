// Adapted from rust_h265 0.4.1 for in-process video conversion (see SOURCE.json).
use crate::media::video_coding::hevc::cabac::{CabacContexts, CabacReader};
use crate::media::video_coding::hevc::cabac_tables::ctx;
use crate::media::video_coding::hevc::error::DecodeError;
use crate::media::video_coding::hevc::pps::Pps;
use crate::media::video_coding::hevc::scaling_list::ScalingList;
use crate::media::video_coding::hevc::sps::Sps;
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResidualPlane {
    Luma,
    Cb,
    Cr,
}
impl ResidualPlane {
    fn c_idx(self) -> usize {
        match self {
            ResidualPlane::Luma => 0,
            ResidualPlane::Cb => 1,
            ResidualPlane::Cr => 2,
        }
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScanOrder {
    Diag,
    Horiz,
    Vert,
}
#[rustfmt::skip]
const DIAG_SCAN_4X4_X: [u8; 16] = [
    0, 0, 1, 0,
    1, 2, 0, 1,
    2, 3, 1, 2,
    3, 2, 3, 3,
];
#[rustfmt::skip]
const DIAG_SCAN_4X4_Y: [u8; 16] = [
    0, 1, 0, 2,
    1, 0, 3, 2,
    1, 0, 3, 2,
    1, 3, 2, 3,
];
#[rustfmt::skip]
const DIAG_SCAN_4X4_INV: [[u8; 4]; 4] = [
    [ 0,  2,  5,  9],
    [ 1,  4,  8, 12],
    [ 3,  7, 11, 14],
    [ 6, 10, 13, 15],
];
#[rustfmt::skip]
const HORIZ_SCAN_4X4_X: [u8; 16] = [
    0, 1, 2, 3,
    0, 1, 2, 3,
    0, 1, 2, 3,
    0, 1, 2, 3,
];
#[rustfmt::skip]
const HORIZ_SCAN_4X4_Y: [u8; 16] = [
    0, 0, 0, 0,
    1, 1, 1, 1,
    2, 2, 2, 2,
    3, 3, 3, 3,
];
#[rustfmt::skip]
const HORIZ_SCAN_4X4_INV: [[u8; 4]; 4] = [
    [ 0,  1,  2,  3],
    [ 4,  5,  6,  7],
    [ 8,  9, 10, 11],
    [12, 13, 14, 15],
];
#[rustfmt::skip]
const VERT_SCAN_4X4_X: [u8; 16] = [
    0, 0, 0, 0,
    1, 1, 1, 1,
    2, 2, 2, 2,
    3, 3, 3, 3,
];
#[rustfmt::skip]
const VERT_SCAN_4X4_Y: [u8; 16] = [
    0, 1, 2, 3,
    0, 1, 2, 3,
    0, 1, 2, 3,
    0, 1, 2, 3,
];
#[rustfmt::skip]
const VERT_SCAN_4X4_INV: [[u8; 4]; 4] = [
    [ 0,  4,  8, 12],
    [ 1,  5,  9, 13],
    [ 2,  6, 10, 14],
    [ 3,  7, 11, 15],
];
const DIAG_SCAN_2X2_X: [u8; 4] = [0, 0, 1, 1];
const DIAG_SCAN_2X2_Y: [u8; 4] = [0, 1, 0, 1];
const DIAG_SCAN_2X2_INV: [[u8; 2]; 2] = [[0, 2], [1, 3]];
const HORIZ_SCAN_2X2_X: [u8; 4] = [0, 1, 0, 1];
const HORIZ_SCAN_2X2_Y: [u8; 4] = [0, 0, 1, 1];
const HORIZ_SCAN_2X2_INV: [[u8; 2]; 2] = [[0, 1], [2, 3]];
const VERT_SCAN_2X2_X: [u8; 4] = [0, 0, 1, 1];
const VERT_SCAN_2X2_Y: [u8; 4] = [0, 1, 0, 1];
const VERT_SCAN_2X2_INV: [[u8; 2]; 2] = [[0, 2], [1, 3]];
#[rustfmt::skip]
const DIAG_SCAN_8X8_INV: [[u8; 8]; 8] = [
    [ 0,  2,  5,  9, 14, 20, 27, 35],
    [ 1,  4,  8, 13, 19, 26, 34, 42],
    [ 3,  7, 12, 18, 25, 33, 41, 48],
    [ 6, 11, 17, 24, 32, 40, 47, 53],
    [10, 16, 23, 31, 39, 46, 52, 57],
    [15, 22, 30, 38, 45, 51, 56, 60],
    [21, 29, 37, 44, 50, 55, 59, 62],
    [28, 36, 43, 49, 54, 58, 61, 63],
];
#[rustfmt::skip]
const DIAG_SCAN_8X8_X: [u8; 64] = [
    0, 0, 1, 0,
    1, 2, 0, 1,
    2, 3, 0, 1,
    2, 3, 4, 0,
    1, 2, 3, 4,
    5, 0, 1, 2,
    3, 4, 5, 6,
    0, 1, 2, 3,
    4, 5, 6, 7,
    1, 2, 3, 4,
    5, 6, 7, 2,
    3, 4, 5, 6,
    7, 3, 4, 5,
    6, 7, 4, 5,
    6, 7, 5, 6,
    7, 6, 7, 7,
];
#[rustfmt::skip]
const DIAG_SCAN_8X8_Y: [u8; 64] = [
    0, 1, 0, 2,
    1, 0, 3, 2,
    1, 0, 4, 3,
    2, 1, 0, 5,
    4, 3, 2, 1,
    0, 6, 5, 4,
    3, 2, 1, 0,
    7, 6, 5, 4,
    3, 2, 1, 0,
    7, 6, 5, 4,
    3, 2, 1, 7,
    6, 5, 4, 3,
    2, 7, 6, 5,
    4, 3, 7, 6,
    5, 4, 7, 6,
    5, 7, 6, 7,
];
const LEVEL_SCALE: [u32; 6] = [40, 45, 51, 57, 64, 72];
const CABAC_MAX_BIN: u32 = 31;
fn decode_last_significant_coeff_xy_prefix(
    cabac: &mut CabacReader,
    contexts: &mut CabacContexts,
    c_idx: usize,
    log2_size: u8,
) -> (u32, u32) {
    let max = (log2_size as u32 * 2) - 1;
    let (ctx_offset, ctx_shift) = if c_idx == 0 {
        let off = 3 * (log2_size as u32 - 2) + ((log2_size as u32 - 1) >> 2);
        let shift = (log2_size as u32 + 1) >> 2;
        (off, shift)
    } else {
        (15, log2_size as u32 - 2)
    };
    let mut x_prefix = 0u32;
    while x_prefix < max {
        let inc = (x_prefix >> ctx_shift) + ctx_offset;
        let bit = cabac
            .decode_bin(&mut contexts.state[ctx::LAST_SIGNIFICANT_COEFF_X_PREFIX + inc as usize]);
        if bit == 0 {
            break;
        }
        x_prefix += 1;
    }
    let mut y_prefix = 0u32;
    while y_prefix < max {
        let inc = (y_prefix >> ctx_shift) + ctx_offset;
        let bit = cabac
            .decode_bin(&mut contexts.state[ctx::LAST_SIGNIFICANT_COEFF_Y_PREFIX + inc as usize]);
        if bit == 0 {
            break;
        }
        y_prefix += 1;
    }
    (x_prefix, y_prefix)
}
fn decode_last_significant_coeff_suffix(cabac: &mut CabacReader, prefix: u32) -> u32 {
    let length = (prefix >> 1) - 1;
    let mut value = cabac.decode_bypass();
    for _ in 1..length {
        value = (value << 1) | cabac.decode_bypass();
    }
    value
}
fn last_significant_coeff_value(prefix: u32, cabac: &mut CabacReader) -> u32 {
    if prefix > 3 {
        let suffix = decode_last_significant_coeff_suffix(cabac, prefix);
        (1 << ((prefix >> 1) - 1)) * (2 + (prefix & 1)) + suffix
    } else {
        prefix
    }
}
fn decode_coded_sub_block_flag(
    cabac: &mut CabacReader,
    contexts: &mut CabacContexts,
    c_idx: usize,
    ctx_cg: u32,
) -> u32 {
    let inc = ctx_cg.min(1) as usize + if c_idx > 0 { 2 } else { 0 };
    cabac.decode_bin(&mut contexts.state[ctx::SIGNIFICANT_COEFF_GROUP_FLAG + inc])
}
fn decode_sig_coeff_flag(
    cabac: &mut CabacReader,
    contexts: &mut CabacContexts,
    x_c: u8,
    y_c: u8,
    scf_offset: usize,
    ctx_idx_map: &[u8; 16],
) -> u32 {
    let inc = ctx_idx_map[((y_c as usize) << 2) + x_c as usize] as usize + scf_offset;
    cabac.decode_bin(&mut contexts.state[ctx::SIGNIFICANT_COEFF_FLAG + inc])
}
fn decode_sig_coeff_flag_dc(
    cabac: &mut CabacReader,
    contexts: &mut CabacContexts,
    scf_offset: usize,
) -> u32 {
    cabac.decode_bin(&mut contexts.state[ctx::SIGNIFICANT_COEFF_FLAG + scf_offset])
}
fn decode_coeff_abs_level_greater1_flag(
    cabac: &mut CabacReader,
    contexts: &mut CabacContexts,
    c_idx: usize,
    inc: u32,
) -> u32 {
    let inc = inc as usize + if c_idx > 0 { 16 } else { 0 };
    cabac.decode_bin(&mut contexts.state[ctx::COEFF_ABS_LEVEL_GREATER1_FLAG + inc])
}
fn decode_coeff_abs_level_greater2_flag(
    cabac: &mut CabacReader,
    contexts: &mut CabacContexts,
    c_idx: usize,
    inc: u32,
) -> u32 {
    let inc = inc as usize + if c_idx > 0 { 4 } else { 0 };
    cabac.decode_bin(&mut contexts.state[ctx::COEFF_ABS_LEVEL_GREATER2_FLAG + inc])
}
fn decode_coeff_abs_level_remaining(
    cabac: &mut CabacReader,
    c_rice_param: u32,
    limited_range: Option<u32>,
) -> u32 {
    if let Some(log2_range) = limited_range {
        let max_prefix_ext = 32 - (3 + log2_range);
        let mut prefix = 0u32;
        while prefix < max_prefix_ext + 3 && cabac.decode_bypass() != 0 {
            prefix += 1;
        }
        if prefix < 3 {
            let mut suffix = 0u32;
            for _ in 0..c_rice_param {
                suffix = (suffix << 1) | cabac.decode_bypass();
            }
            return (prefix << c_rice_param) + suffix;
        }
        let prefix_len = prefix - 3;
        let suffix_len = if prefix_len == max_prefix_ext {
            log2_range.saturating_sub(c_rice_param)
        } else {
            prefix_len
        };
        let mut code = 0u64;
        for _ in 0..(suffix_len + c_rice_param).min(32) {
            code = (code << 1) | cabac.decode_bypass() as u64;
        }
        let val = code + ((((1u64 << prefix_len) - 1) + 3) << c_rice_param);
        return val.min(u32::MAX as u64) as u32;
    }
    let mut prefix = 0u32;
    while prefix < CABAC_MAX_BIN && cabac.decode_bypass() != 0 {
        prefix += 1;
    }
    if prefix < 3 {
        let mut suffix = 0u32;
        for _ in 0..c_rice_param {
            suffix = (suffix << 1) | cabac.decode_bypass();
        }
        (prefix << c_rice_param) + suffix
    } else {
        let prefix_minus3 = prefix - 3;
        let mut suffix = 0u64;
        let num_suffix_bits = (prefix_minus3 + c_rice_param).min(32);
        for _ in 0..num_suffix_bits {
            suffix = (suffix << 1) | cabac.decode_bypass() as u64;
        }
        let val = (((1u64 << prefix_minus3) + 2) << c_rice_param) + suffix;
        val.min(u32::MAX as u64) as u32
    }
}
fn decode_coeff_sign_flag(cabac: &mut CabacReader, nb: u8) -> u32 {
    let mut ret = 0u32;
    for _ in 0..nb {
        ret = (ret << 1) | cabac.decode_bypass();
    }
    ret
}
#[rustfmt::skip]
const SIG_CTX_IDX_MAP: [u8; 5 * 16] = [
    0, 1, 4, 5, 2, 3, 4, 5, 6, 6, 8, 8, 7, 7, 8, 8,
    1, 1, 1, 0, 1, 1, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0,
    2, 2, 2, 2, 1, 1, 1, 1, 0, 0, 0, 0, 0, 0, 0, 0,
    2, 1, 0, 0, 2, 1, 0, 0, 2, 1, 0, 0, 2, 1, 0, 0,
    2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2,
];
#[derive(Clone)]
pub struct ResidualBlock {
    pub coeffs: Vec<i16>,
    pub last_sig_x: u32,
    pub last_sig_y: u32,
    pub nz_cols: u8,
    pub nz_rows: u8,
    pub transform_skip: bool,
    pub cu_transquant_bypass: bool,
    pub coeffs_wide: Option<Vec<i32>>,
    pub log2_range: u32,
}
fn compute_dequant_scale(qp: i32, log2_trafo_size: u8, bit_depth: u8) -> (u32, u32, u32) {
    let shift = (bit_depth as u32 + log2_trafo_size as u32).saturating_sub(5);
    let add = if shift > 0 { 1u32 << (shift - 1) } else { 0 };
    let qp = qp.max(0) as usize;
    let scale = LEVEL_SCALE[qp % 6] << (qp / 6).min(31);
    (shift, add, scale)
}
pub fn decode_residual_coding(
    cabac: &mut CabacReader,
    contexts: &mut CabacContexts,
    sps: &Sps,
    pps: &Pps,
    log2_trafo_size: u8,
    plane: ResidualPlane,
    qp: i32,
    scan_idx: ScanOrder,
    is_intra: bool,
    intra_mode: u8,
    cu_transquant_bypass: bool,
    buffer: Vec<i16>,
) -> Result<ResidualBlock, DecodeError> {
    let rext = &sps.range;
    let transform_skip = !cu_transquant_bypass
        && pps.transform_skip_enabled_flag
        && log2_trafo_size <= pps.log2_max_transform_skip_block_size
        && {
            let inc = if plane == ResidualPlane::Luma { 0 } else { 1 };
            cabac.decode_bin(&mut contexts.state[ctx::TRANSFORM_SKIP_FLAG + inc]) != 0
        };
    let ts_or_bypass = transform_skip || cu_transquant_bypass;
    let chroma_inc = usize::from(plane != ResidualPlane::Luma);
    let mut rdpcm_vertical = false;
    let explicit_rdpcm = !is_intra
        && rext.explicit_rdpcm_enabled_flag
        && ts_or_bypass
        && cabac.decode_bin(&mut contexts.state[ctx::EXPLICIT_RDPCM_FLAG + chroma_inc]) != 0;
    if explicit_rdpcm {
        rdpcm_vertical =
            cabac.decode_bin(&mut contexts.state[ctx::EXPLICIT_RDPCM_DIR_FLAG + chroma_inc]) != 0;
    }
    let implicit_rdpcm = is_intra
        && rext.implicit_rdpcm_enabled_flag
        && ts_or_bypass
        && (intra_mode == 10 || intra_mode == 26);
    if implicit_rdpcm {
        rdpcm_vertical = intra_mode == 26;
    }
    let rdpcm = explicit_rdpcm || implicit_rdpcm;
    let single_sig_ctx = rext.transform_skip_context_enabled_flag && ts_or_bypass;
    let persistent_rice = rext.persistent_rice_adaptation_enabled_flag;
    let sb_type = 2 * usize::from(plane == ResidualPlane::Luma) + usize::from(ts_or_bypass);
    let extended = rext.extended_precision_processing_flag;
    let trafo_size = 1usize << log2_trafo_size;
    let c_idx = plane.c_idx();
    let mut coeffs = buffer;
    coeffs.clear();
    coeffs.resize(trafo_size * trafo_size, 0);
    let (last_x_prefix, last_y_prefix) =
        decode_last_significant_coeff_xy_prefix(cabac, contexts, c_idx, log2_trafo_size);
    let mut last_sig_x = last_significant_coeff_value(last_x_prefix, cabac);
    let mut last_sig_y = last_significant_coeff_value(last_y_prefix, cabac);
    if scan_idx == ScanOrder::Vert {
        std::mem::swap(&mut last_sig_x, &mut last_sig_y);
    }
    let x_cg_last = (last_sig_x >> 2) as usize;
    let y_cg_last = (last_sig_y >> 2) as usize;
    let (scan_x_off, scan_y_off, scan_x_cg, scan_y_cg);
    let mut num_coeff: u32;
    {
        let last_x_c = (last_sig_x & 3) as usize;
        let last_y_c = (last_sig_y & 3) as usize;
        match scan_idx {
            ScanOrder::Diag => {
                scan_x_off = &DIAG_SCAN_4X4_X[..];
                scan_y_off = &DIAG_SCAN_4X4_Y[..];
                num_coeff = DIAG_SCAN_4X4_INV[last_y_c][last_x_c] as u32;
            }
            ScanOrder::Horiz => {
                scan_x_off = &HORIZ_SCAN_4X4_X[..];
                scan_y_off = &HORIZ_SCAN_4X4_Y[..];
                num_coeff = HORIZ_SCAN_4X4_INV[last_y_c][last_x_c] as u32;
            }
            ScanOrder::Vert => {
                scan_x_off = &VERT_SCAN_4X4_X[..];
                scan_y_off = &VERT_SCAN_4X4_Y[..];
                num_coeff = VERT_SCAN_4X4_INV[last_y_c][last_x_c] as u32;
            }
        }
        match trafo_size {
            4 => {
                scan_x_cg = &SCAN_1X1[..];
                scan_y_cg = &SCAN_1X1[..];
            }
            8 => match scan_idx {
                ScanOrder::Diag => {
                    num_coeff += (DIAG_SCAN_2X2_INV[y_cg_last][x_cg_last] as u32) << 4;
                    scan_x_cg = &DIAG_SCAN_2X2_X[..];
                    scan_y_cg = &DIAG_SCAN_2X2_Y[..];
                }
                ScanOrder::Horiz => {
                    num_coeff += (HORIZ_SCAN_2X2_INV[y_cg_last][x_cg_last] as u32) << 4;
                    scan_x_cg = &HORIZ_SCAN_2X2_X[..];
                    scan_y_cg = &HORIZ_SCAN_2X2_Y[..];
                }
                ScanOrder::Vert => {
                    num_coeff += (VERT_SCAN_2X2_INV[y_cg_last][x_cg_last] as u32) << 4;
                    scan_x_cg = &VERT_SCAN_2X2_X[..];
                    scan_y_cg = &VERT_SCAN_2X2_Y[..];
                }
            },
            16 => {
                num_coeff += (DIAG_SCAN_4X4_INV[y_cg_last][x_cg_last] as u32) << 4;
                scan_x_cg = &DIAG_SCAN_4X4_X[..];
                scan_y_cg = &DIAG_SCAN_4X4_Y[..];
            }
            32 => {
                num_coeff += (DIAG_SCAN_8X8_INV[y_cg_last][x_cg_last] as u32) << 4;
                scan_x_cg = &DIAG_SCAN_8X8_X[..];
                scan_y_cg = &DIAG_SCAN_8X8_Y[..];
            }
            _ => {
                return Err(DecodeError::InvalidSyntax("invalid trafo_size"));
            }
        }
    }
    num_coeff += 1;
    let num_last_subset = ((num_coeff - 1) >> 4) as usize;
    let bd = if plane == ResidualPlane::Luma {
        sps.bit_depth_luma
    } else {
        sps.bit_depth_chroma
    };
    let qp_bd_offset = 6 * (bd as i32 - 8);
    let (_, _, scale) = compute_dequant_scale(qp + qp_bd_offset, log2_trafo_size, bd);
    let log2_range: u32 = if extended {
        (bd as u32 + 6).max(15)
    } else {
        15
    };
    let limited_range = extended.then_some(log2_range);
    let mut transform_shift = log2_range as i32 - bd as i32 - log2_trafo_size as i32;
    if transform_skip && extended {
        transform_shift = transform_shift.max(0);
    }
    let shift = (10 - transform_shift) as u32;
    let add = 1u32 << (shift - 1);
    let (coeff_min, coeff_max) = (-(1i64 << log2_range), (1i64 << log2_range) - 1);
    let wide = log2_range > 15 && !cu_transquant_bypass;
    let mut coeffs_wide: Vec<i32> = if wide {
        vec![0; trafo_size * trafo_size]
    } else {
        Vec::new()
    };
    let (scale_matrix, dc_scale) = if transform_skip && log2_trafo_size > 2 {
        (None, 16)
    } else {
        resolve_scaling_matrix(sps, pps, log2_trafo_size, c_idx, is_intra)
    };
    let mut significant_coeff_group_flag = [[false; 8]; 8];
    let mut greater1_ctx: u32 = 1;
    let (mut nz_cg_cols, mut nz_cg_rows) = (0u8, 0u8);
    for i in (0..=num_last_subset).rev() {
        let offset = i << 4;
        let x_cg = scan_x_cg[i] as usize;
        let y_cg = scan_y_cg[i] as usize;
        let mut implicit_non_zero_coeff = false;
        if i < num_last_subset && i > 0 {
            let mut ctx_cg = 0u32;
            if x_cg < (1 << (log2_trafo_size - 2)) - 1
                && significant_coeff_group_flag[y_cg][x_cg + 1]
            {
                ctx_cg += 1;
            }
            if y_cg < (1 << (log2_trafo_size - 2)) - 1
                && significant_coeff_group_flag[y_cg + 1][x_cg]
            {
                ctx_cg += 1;
            }
            significant_coeff_group_flag[y_cg][x_cg] =
                decode_coded_sub_block_flag(cabac, contexts, c_idx, ctx_cg) != 0;
            implicit_non_zero_coeff = true;
        } else {
            significant_coeff_group_flag[y_cg][x_cg] =
                (x_cg == x_cg_last && y_cg == y_cg_last) || (x_cg == 0 && y_cg == 0);
        }
        let mut prev_sig = 0u32;
        if x_cg < (((1 << log2_trafo_size) - 1) >> 2)
            && significant_coeff_group_flag[y_cg][x_cg + 1]
        {
            prev_sig |= 1;
        }
        if y_cg < (((1 << log2_trafo_size) - 1) >> 2)
            && significant_coeff_group_flag[y_cg + 1][x_cg]
        {
            prev_sig |= 2;
        }
        let last_scan_pos = (num_coeff as i32) - (offset as i32) - 1;
        let mut significant_coeff_flag_idx: [u8; 16] = [0; 16];
        let mut nb_significant_coeff_flag = 0u8;
        let n_end_initial: i32 = if i == num_last_subset {
            significant_coeff_flag_idx[0] = last_scan_pos as u8;
            nb_significant_coeff_flag = 1;
            last_scan_pos - 1
        } else {
            15
        };
        if significant_coeff_group_flag[y_cg][x_cg] && n_end_initial >= 0 {
            let ctx_idx_map_p: &[u8; 16];
            let mut scf_offset: usize = 0;
            if c_idx != 0 {
                scf_offset = 27;
            }
            if single_sig_ctx {
                ctx_idx_map_p = (&SIG_CTX_IDX_MAP[64..80]).try_into().unwrap();
                scf_offset = if c_idx == 0 { 40 } else { 41 };
            } else if log2_trafo_size == 2 {
                ctx_idx_map_p = (&SIG_CTX_IDX_MAP[0..16]).try_into().unwrap();
            } else {
                let map_idx = ((prev_sig + 1) << 4) as usize;
                ctx_idx_map_p = (&SIG_CTX_IDX_MAP[map_idx..map_idx + 16])
                    .try_into()
                    .unwrap();
                if c_idx == 0 {
                    if x_cg > 0 || y_cg > 0 {
                        scf_offset += 3;
                    }
                    if log2_trafo_size == 3 {
                        scf_offset += if scan_idx == ScanOrder::Diag { 9 } else { 15 };
                    } else {
                        scf_offset += 21;
                    }
                } else if log2_trafo_size == 3 {
                    scf_offset += 9;
                } else {
                    scf_offset += 12;
                }
            }
            let mut n = n_end_initial;
            while n > 0 {
                let x_c = scan_x_off[n as usize];
                let y_c = scan_y_off[n as usize];
                if decode_sig_coeff_flag(cabac, contexts, x_c, y_c, scf_offset, ctx_idx_map_p) != 0
                {
                    significant_coeff_flag_idx[nb_significant_coeff_flag as usize] = n as u8;
                    nb_significant_coeff_flag += 1;
                    implicit_non_zero_coeff = false;
                }
                n -= 1;
            }
            if !implicit_non_zero_coeff {
                let scf_offset_0 = if single_sig_ctx {
                    if c_idx == 0 { 42 } else { 43 }
                } else if i == 0 {
                    if c_idx == 0 { 0 } else { 27 }
                } else {
                    2 + scf_offset
                };
                if decode_sig_coeff_flag_dc(cabac, contexts, scf_offset_0) != 0 {
                    significant_coeff_flag_idx[nb_significant_coeff_flag as usize] = 0;
                    nb_significant_coeff_flag += 1;
                }
            } else {
                significant_coeff_flag_idx[nb_significant_coeff_flag as usize] = 0;
                nb_significant_coeff_flag += 1;
            }
        }
        let n_end = nb_significant_coeff_flag;
        if n_end == 0 {
            continue;
        }
        nz_cg_cols = nz_cg_cols.max(x_cg as u8 + 1);
        nz_cg_rows = nz_cg_rows.max(y_cg as u8 + 1);
        let mut ctx_set = if i > 0 && c_idx == 0 { 2u32 } else { 0 };
        if i != num_last_subset && greater1_ctx == 0 {
            ctx_set += 1;
        }
        greater1_ctx = 1;
        let mut coeff_abs_level_greater1_flag = [0u8; 8];
        let mut first_greater1_idx: i32 = -1;
        let mut escape_data_present = n_end > 8;
        let g1_count = (n_end as usize).min(8);
        for (m, slot) in coeff_abs_level_greater1_flag
            .iter_mut()
            .enumerate()
            .take(g1_count)
        {
            let inc = (ctx_set << 2) + greater1_ctx;
            let bit = decode_coeff_abs_level_greater1_flag(cabac, contexts, c_idx, inc);
            *slot = bit as u8;
            if bit != 0 {
                greater1_ctx = 0;
                if first_greater1_idx == -1 {
                    first_greater1_idx = m as i32;
                } else {
                    escape_data_present = true;
                }
            } else if greater1_ctx > 0 && greater1_ctx < 3 {
                greater1_ctx += 1;
            }
        }
        let last_nz_pos_in_cg = significant_coeff_flag_idx[0] as i32;
        let first_nz_pos_in_cg = significant_coeff_flag_idx[(n_end as usize) - 1] as i32;
        if first_greater1_idx != -1 {
            let greater2 =
                decode_coeff_abs_level_greater2_flag(cabac, contexts, c_idx, ctx_set) as u8;
            coeff_abs_level_greater1_flag[first_greater1_idx as usize] += greater2;
            escape_data_present |= greater2 != 0;
        }
        let sign_hidden = pps.sign_data_hiding_enabled_flag
            && !cu_transquant_bypass
            && !rdpcm
            && (last_nz_pos_in_cg - first_nz_pos_in_cg >= 4);
        if rext.cabac_bypass_alignment_enabled_flag && escape_data_present {
            cabac.align_bypass();
        }
        let sign_nb = if sign_hidden { n_end - 1 } else { n_end };
        let coeff_sign_flag = decode_coeff_sign_flag(cabac, sign_nb);
        let mut sign_bits: u32 = (coeff_sign_flag << (16 - sign_nb)) & 0xffff;
        let mut c_rice_param = if persistent_rice {
            (u32::from(contexts.stat_coeff[sb_type]) / 4).min(31)
        } else {
            0
        };
        let mut rice_updated = false;
        let mut update_rice = |c_rice_param: &mut u32, level: i64, remaining: i64| {
            if level > (3i64 << *c_rice_param) {
                *c_rice_param = if persistent_rice {
                    (*c_rice_param + 1).min(31)
                } else {
                    (*c_rice_param + 1).min(4)
                };
            }
            if persistent_rice && !rice_updated {
                let stat = &mut contexts.stat_coeff[sb_type];
                let init = u32::from(*stat) / 4;
                if remaining >= (3i64 << init) {
                    *stat = stat.saturating_add(1);
                } else if 2 * remaining < (1i64 << init) && *stat > 0 {
                    *stat -= 1;
                }
                rice_updated = true;
            }
        };
        let mut sum_abs: i64 = 0;
        for m in 0..n_end as usize {
            let n = significant_coeff_flag_idx[m] as usize;
            let x_c = (x_cg << 2) + scan_x_off[n] as usize;
            let y_c = (y_cg << 2) + scan_y_off[n] as usize;
            let mut trans_coeff_level: i64;
            if m < 8 {
                trans_coeff_level = 1 + coeff_abs_level_greater1_flag[m] as i64;
                let needed_for_remaining = if m as i32 == first_greater1_idx { 3 } else { 2 };
                if trans_coeff_level == needed_for_remaining {
                    let last =
                        decode_coeff_abs_level_remaining(cabac, c_rice_param, limited_range) as i64;
                    trans_coeff_level += last;
                    update_rice(&mut c_rice_param, trans_coeff_level, last);
                }
            } else {
                let last =
                    decode_coeff_abs_level_remaining(cabac, c_rice_param, limited_range) as i64;
                trans_coeff_level = 1 + last;
                update_rice(&mut c_rice_param, trans_coeff_level, last);
            }
            if sign_hidden {
                sum_abs += trans_coeff_level;
                if (n as i32) == first_nz_pos_in_cg && (sum_abs & 1) != 0 {
                    trans_coeff_level = -trans_coeff_level;
                }
            }
            if (sign_bits >> 15) != 0 {
                trans_coeff_level = -trans_coeff_level;
            }
            sign_bits = (sign_bits << 1) & 0xffff;
            if cu_transquant_bypass {
                coeffs[y_c * trafo_size + x_c] = trans_coeff_level as i16;
            } else {
                let scale_m: u32 = match &scale_matrix {
                    Some(sm) => {
                        if x_c != 0 || y_c != 0 || log2_trafo_size < 4 {
                            let pos = match log2_trafo_size {
                                3 => (y_c << 3) + x_c,
                                4 => ((y_c >> 1) << 3) + (x_c >> 1),
                                5 => ((y_c >> 2) << 3) + (x_c >> 2),
                                _ => (y_c << 2) + x_c, // log2 == 2 (4×4)
                            };
                            sm[pos] as u32
                        } else {
                            dc_scale as u32
                        }
                    }
                    None => 16,
                };
                let dq = (trans_coeff_level * scale as i64 * scale_m as i64 + add as i64) >> shift;
                let dq = dq.clamp(coeff_min, coeff_max);
                if wide {
                    coeffs_wide[y_c * trafo_size + x_c] = dq as i32;
                } else {
                    coeffs[y_c * trafo_size + x_c] = dq as i16;
                }
            }
        }
    }
    let rotate = rext.transform_skip_rotation_enabled_flag
        && log2_trafo_size == 2
        && is_intra
        && ts_or_bypass;
    if transform_skip {
        let mut wide_or_narrow: Vec<i32> = if wide {
            std::mem::take(&mut coeffs_wide)
        } else {
            coeffs.iter().map(|&c| c as i32).collect()
        };
        if rotate {
            wide_or_narrow.reverse();
        }
        let ts_shift = transform_shift;
        for (dst, &c) in coeffs.iter_mut().zip(&wide_or_narrow) {
            let v = if ts_shift > 0 {
                (c + (1 << (ts_shift - 1))) >> ts_shift
            } else {
                c << -ts_shift
            };
            *dst = v as i16;
        }
    } else if rotate {
        coeffs.reverse();
    }
    if rdpcm {
        if rdpcm_vertical {
            for i in trafo_size..coeffs.len() {
                coeffs[i] = coeffs[i].wrapping_add(coeffs[i - trafo_size]);
            }
        } else {
            for row in coeffs.chunks_exact_mut(trafo_size) {
                for x in 1..trafo_size {
                    row[x] = row[x].wrapping_add(row[x - 1]);
                }
            }
        }
    }
    Ok(ResidualBlock {
        coeffs,
        last_sig_x,
        last_sig_y,
        nz_cols: nz_cg_cols * 4,
        nz_rows: nz_cg_rows * 4,
        transform_skip,
        cu_transquant_bypass,
        coeffs_wide: (wide && !transform_skip).then_some(coeffs_wide),
        log2_range,
    })
}
fn resolve_scaling_matrix(
    sps: &Sps,
    pps: &Pps,
    log2_trafo_size: u8,
    c_idx: usize,
    is_intra: bool,
) -> (Option<[u8; 64]>, u8) {
    if !sps.scaling_list_enabled_flag {
        return (None, 16);
    }
    let sl: &ScalingList = if pps.pps_scaling_list_data_present_flag {
        pps.scaling_list.as_ref().unwrap()
    } else {
        sps.scaling_list.as_ref().unwrap()
    };
    let intra_base = if is_intra { 0 } else { 3 };
    let matrix_id = intra_base + c_idx;
    let size_id = if log2_trafo_size == 5 && c_idx != 0 {
        2
    } else {
        (log2_trafo_size - 2) as usize
    };
    let matrix = sl.sl[size_id][matrix_id];
    let dc_scale = if log2_trafo_size >= 4 {
        sl.sl_dc[size_id - 2][matrix_id]
    } else {
        matrix[0]
    };
    (Some(matrix), dc_scale)
}
const SCAN_1X1: [u8; 1] = [0];
