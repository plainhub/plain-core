// Adapted from h264r-encoder 0.2.0 for in-process video conversion (see SOURCE.json).
use crate::media::video_coding::avc::deblock::BlockDeblockInfo;
use crate::media::video_coding::avc::frame::FrameBuf;
use crate::media::video_coding::avc::intra::pred4::{Intra4x4Ref, predict_4x4};
use crate::media::video_coding::avc::intra::{Intra4x4Mode, IntraChromaMode};
use crate::media::video_coding::avc::tables::scan::{
    BLOCK_4X4_INDEX, BLOCK_4X4_XY, FLAT_SCALING_4X4,
};
use crate::media::video_coding::avc::transform::dct4::{
    add_residual_4x4, forward_4x4, inverse_4x4,
};
use crate::media::video_coding::avc::transform::quant::{dequant_4x4, quant_4x4};
use crate::media::video_coding::encode::cost::{lambda_motion, satd_4x4};
use crate::media::video_coding::encode::encoder::EncState;
use crate::media::video_coding::encode::mb::copy_mb_planes;
pub(crate) struct Intra4x4Prep {
    pub(crate) modes: [u8; 16],
    pub(crate) luma_q: [[i32; 16]; 16],
    pub(crate) cbp_luma: u8,
    pub(crate) recon_y: [u8; 256],
    pub(crate) total_cost: u32,
}
pub(crate) fn intra_4x4_mpm(
    state: &EncState,
    modes: &[u8; 16],
    mb_x: usize,
    mb_y: usize,
    ox: u8,
    oy: u8,
) -> u8 {
    let bx_in_mb = usize::from(ox / 4);
    let by_in_mb = usize::from(oy / 4);
    let bx = mb_x * 4 + bx_in_mb;
    let by = mb_y * 4 + by_in_mb;
    if bx == 0 || by == 0 {
        return 2;
    }
    let left_mode = if bx_in_mb > 0 {
        modes[BLOCK_4X4_INDEX[by_in_mb][bx_in_mb - 1]]
    } else {
        state.intra_4x4_mode[state.b4_idx(bx - 1, by)]
    };
    let top_mode = if by_in_mb > 0 {
        modes[BLOCK_4X4_INDEX[by_in_mb - 1][bx_in_mb]]
    } else {
        state.intra_4x4_mode[state.b4_idx(bx, by - 1)]
    };
    left_mode.min(top_mode)
}
fn gather_intra_4x4_ref_mb(
    recon: &FrameBuf,
    recon_y: &[u8; 256],
    px: usize,
    py: usize,
    ox: usize,
    oy: usize,
    blk_idx: usize,
) -> Intra4x4Ref {
    let stride = recon.y_stride();
    let has_top = py > 0;
    let has_left = px > 0;
    let mut top = [128u8; 8];
    let mut left = [128u8; 4];
    if has_top {
        let tr_avail = px + 4 < recon.coded_width && !matches!(blk_idx, 3 | 7 | 11 | 13 | 15);
        for (i, slot) in top.iter_mut().take(4).enumerate() {
            *slot = if oy == 0 {
                recon.y[(py - 1) * stride + px + i]
            } else {
                recon_y[(oy - 1) * 16 + ox + i]
            };
        }
        if tr_avail {
            for (i, slot) in top[4..8].iter_mut().enumerate() {
                *slot = if oy == 0 {
                    recon.y[(py - 1) * stride + px + 4 + i]
                } else {
                    recon_y[(oy - 1) * 16 + ox + 4 + i]
                };
            }
        } else {
            let edge = top[3];
            top[4..8].fill(edge);
        }
    }
    if has_left {
        for (i, slot) in left.iter_mut().enumerate() {
            *slot = if ox == 0 {
                recon.y[(py + i) * stride + px - 1]
            } else {
                recon_y[(oy + i) * 16 + ox - 1]
            };
        }
    }
    let top_left = if has_top && has_left {
        if ox > 0 && oy > 0 {
            recon_y[(oy - 1) * 16 + ox - 1]
        } else {
            recon.y[(py - 1) * stride + px - 1]
        }
    } else {
        128
    };
    Intra4x4Ref {
        top,
        left,
        top_left,
        has_top,
        has_left,
    }
}
pub(crate) const fn legal_intra_4x4_modes(has_top: bool, has_left: bool) -> &'static [u8] {
    match (has_top, has_left) {
        (false, false) => &[2],
        (false, true) => &[1, 2, 8],
        (true, false) => &[0, 2, 3, 7],
        (true, true) => &[0, 1, 2, 3, 4, 5, 6, 7, 8],
    }
}
pub(crate) fn prepare_intra_4x4_mb(
    src: &FrameBuf,
    recon: &FrameBuf,
    state: &EncState,
    mb_x: usize,
    mb_y: usize,
    qp: u8,
) -> Intra4x4Prep {
    let src_stride = src.y_stride();
    let lambda = lambda_motion(qp);
    let mut recon_y = [0u8; 256];
    let mut modes = [2u8; 16];
    let mut luma_q = [[0i32; 16]; 16];
    let mut cbp_luma = 0u8;
    let mut total_cost = 0u32;
    for (blk_idx, &(ox, oy)) in BLOCK_4X4_XY.iter().enumerate() {
        let ox_u = usize::from(ox);
        let oy_u = usize::from(oy);
        let px = mb_x * 16 + ox_u;
        let py = mb_y * 16 + oy_u;
        let ref4 = gather_intra_4x4_ref_mb(recon, &recon_y, px, py, ox_u, oy_u, blk_idx);
        let mpm = intra_4x4_mpm(state, &modes, mb_x, mb_y, ox, oy);
        let legal = legal_intra_4x4_modes(ref4.has_top, ref4.has_left);
        let mut best_mode = 2u8;
        let mut best_pred = [0u8; 16];
        let mut best_cost = u32::MAX;
        for &mode_u8 in legal {
            let Some(mode) = Intra4x4Mode::from_u8(mode_u8) else {
                continue;
            };
            let mut pred = [0u8; 16];
            predict_4x4(mode, &ref4, &mut pred, 4);
            let satd = satd_4x4(&src.y[py * src_stride + px..], src_stride, &pred, 4);
            let mode_bits = if mode_u8 == mpm { 1 } else { 4 };
            let cost = satd.saturating_add(lambda.saturating_mul(mode_bits));
            if cost < best_cost {
                best_cost = cost;
                best_mode = mode_u8;
                best_pred = pred;
            }
        }
        modes[blk_idx] = best_mode;
        total_cost = total_cost.saturating_add(best_cost);
        let mut diff = [0i16; 16];
        for r in 0..4 {
            let src_row = &src.y[(py + r) * src_stride + px..(py + r) * src_stride + px + 4];
            let pred_row = &best_pred[r * 4..r * 4 + 4];
            for (c, (&s, &p)) in src_row.iter().zip(pred_row.iter()).enumerate() {
                diff[r * 4 + c] = i16::from(s) - i16::from(p);
            }
        }
        let fwd = forward_4x4(&diff);
        let q = quant_4x4(&fwd, qp, true, &FLAT_SCALING_4X4);
        luma_q[blk_idx] = q;
        for (r, row) in best_pred.as_chunks::<4>().0.iter().enumerate() {
            let off = (oy_u + r) * 16 + ox_u;
            recon_y[off..off + 4].copy_from_slice(row);
        }
        if q.iter().any(|&v| v != 0) {
            cbp_luma |= 1 << (blk_idx / 4);
            let dq = dequant_4x4(&q, qp, &FLAT_SCALING_4X4);
            let res = inverse_4x4(&dq);
            add_residual_4x4(&mut recon_y[oy_u * 16 + ox_u..], 16, &res);
        }
    }
    Intra4x4Prep {
        modes,
        luma_q,
        cbp_luma,
        recon_y,
        total_cost,
    }
}
pub(crate) fn recon_intra_4x4_mb(
    recon: &mut FrameBuf,
    state: &mut EncState,
    mb_x: usize,
    mb_y: usize,
    i4x4: &Intra4x4Prep,
    pred_u: &[u8; 64],
    pred_v: &[u8; 64],
    chroma_mode: IntraChromaMode,
    cbp_chroma: u8,
    tc_luma: &[u8; 16],
) {
    copy_mb_planes(recon, mb_x, mb_y, &i4x4.recon_y, pred_u, pred_v);
    let mb_addr = mb_y * state.mb_w + mb_x;
    state.mb_is_intra[mb_addr] = true;
    state.mb_is_i_nxn[mb_addr] = true;
    state.mb_transform_8x8[mb_addr] = false;
    state.mb_skip[mb_addr] = false;
    state.mb_is_direct[mb_addr] = false;
    state.mb_cbp[mb_addr] = (cbp_chroma << 4) | i4x4.cbp_luma;
    state.intra_chroma_mode[mb_addr] = chroma_mode as u8;
    state.cbf_luma_dc[mb_addr] = false;
    for (blk_idx, &(ox, oy)) in BLOCK_4X4_XY.iter().enumerate() {
        let bx = mb_x * 4 + usize::from(ox / 4);
        let by = mb_y * 4 + usize::from(oy / 4);
        let idx = state.b4_idx(bx, by);
        let tc = tc_luma[blk_idx];
        state.intra_4x4_mode[idx] = i4x4.modes[blk_idx];
        state.nz_luma[idx] = tc;
        state.cbf_luma_ac[idx] = tc > 0;
        state.clear_block_motion(idx);
        state.deblock_info[idx] = BlockDeblockInfo {
            is_intra: true,
            has_nz_coeff: tc > 0,
            ref_poc: [None, None],
            mv: [[0, 0], [0, 0]],
        };
    }
}
