// Adapted from h264r-encoder 0.2.0 for in-process video conversion (see SOURCE.json).
use crate::media::video_coding::avc::deblock::BlockDeblockInfo;
use crate::media::video_coding::avc::frame::FrameBuf;
use crate::media::video_coding::avc::intra::pred8::{Intra8x8Ref, predict_8x8};
use crate::media::video_coding::avc::intra::{Intra4x4Mode, IntraChromaMode};
use crate::media::video_coding::avc::tables::scan::FLAT_SCALING_8X8;
use crate::media::video_coding::avc::transform::dct8::{
    add_residual_8x8, forward_8x8, inverse_8x8,
};
use crate::media::video_coding::avc::transform::quant::{dequant_8x8, quant_8x8};
use crate::media::video_coding::encode::cost::{lambda_motion, satd_8x8};
use crate::media::video_coding::encode::encoder::EncState;
use crate::media::video_coding::encode::intra4x4::legal_intra_4x4_modes;
use crate::media::video_coding::encode::mb::copy_mb_planes;
pub(crate) struct Intra8x8Prep {
    pub(crate) modes: [u8; 4],
    pub(crate) luma_q: [[i32; 64]; 4],
    pub(crate) cbp_luma: u8,
    pub(crate) recon_y: [u8; 256],
    pub(crate) total_cost: u32,
}
pub(crate) fn intra_8x8_mpm(
    state: &EncState,
    modes: &[u8; 4],
    mb_x: usize,
    mb_y: usize,
    blk8: usize,
) -> u8 {
    let bx_in_mb = (blk8 & 1) * 2;
    let by_in_mb = (blk8 >> 1) * 2;
    let bx = mb_x * 4 + bx_in_mb;
    let by = mb_y * 4 + by_in_mb;
    if bx == 0 || by == 0 {
        return 2;
    }
    let left_mode = if (blk8 & 1) > 0 {
        modes[blk8 - 1]
    } else {
        state.intra_4x4_mode[state.b4_idx(bx - 1, by)]
    };
    let top_mode = if (blk8 >> 1) > 0 {
        modes[blk8 - 2]
    } else {
        state.intra_4x4_mode[state.b4_idx(bx, by - 1)]
    };
    left_mode.min(top_mode)
}
fn gather_intra_8x8_ref_mb(
    recon: &FrameBuf,
    recon_y: &[u8; 256],
    px: usize,
    py: usize,
    ox: usize,
    oy: usize,
) -> Intra8x8Ref {
    let stride = recon.y_stride();
    let has_top = py > 0;
    let has_left = px > 0;
    let has_top_left = has_top && has_left;
    let mut top = [128u8; 16];
    let mut left = [128u8; 8];
    if has_top {
        for (i, slot) in top.iter_mut().take(8).enumerate() {
            *slot = if oy == 0 {
                recon.y[(py - 1) * stride + px + i]
            } else {
                recon_y[(oy - 1) * 16 + ox + i]
            };
        }
        let tr_avail = px + 8 < recon.coded_width && !(ox == 8 && oy == 8);
        if tr_avail {
            for (i, slot) in top[8..16].iter_mut().enumerate() {
                *slot = if oy == 0 {
                    recon.y[(py - 1) * stride + px + 8 + i]
                } else {
                    recon_y[(oy - 1) * 16 + ox + 8 + i]
                };
            }
        } else {
            let edge = top[7];
            top[8..16].fill(edge);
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
    let top_left = if has_top_left {
        if ox > 0 && oy > 0 {
            recon_y[(oy - 1) * 16 + ox - 1]
        } else {
            recon.y[(py - 1) * stride + px - 1]
        }
    } else {
        128
    };
    Intra8x8Ref {
        top,
        left,
        top_left,
        has_top,
        has_left,
        has_top_left,
    }
}
pub(crate) fn prepare_intra_8x8_mb(
    src: &FrameBuf,
    recon: &FrameBuf,
    state: &EncState,
    mb_x: usize,
    mb_y: usize,
    qp: u8,
) -> Intra8x8Prep {
    let src_stride = src.y_stride();
    let lambda = lambda_motion(qp);
    let mut recon_y = [0u8; 256];
    let mut modes = [2u8; 4];
    let mut luma_q = [[0i32; 64]; 4];
    let mut cbp_luma = 0u8;
    let mut total_cost = 0u32;
    for blk8 in 0..4usize {
        let ox = (blk8 & 1) * 8;
        let oy = (blk8 >> 1) * 8;
        let px = mb_x * 16 + ox;
        let py = mb_y * 16 + oy;
        let ref8 = gather_intra_8x8_ref_mb(recon, &recon_y, px, py, ox, oy);
        let mpm = intra_8x8_mpm(state, &modes, mb_x, mb_y, blk8);
        let legal = legal_intra_4x4_modes(ref8.has_top, ref8.has_left);
        let mut best_mode = 2u8;
        let mut best_pred = [0u8; 64];
        let mut best_cost = u32::MAX;
        for &mode_u8 in legal {
            let Some(mode) = Intra4x4Mode::from_u8(mode_u8) else {
                continue;
            };
            let mut pred = [0u8; 64];
            predict_8x8(mode, &ref8, &mut pred, 8);
            let satd = satd_8x8(&src.y[py * src_stride + px..], src_stride, &pred, 8);
            let mode_bits = if mode_u8 == mpm { 1 } else { 4 };
            let cost = satd.saturating_add(lambda.saturating_mul(mode_bits));
            if cost < best_cost {
                best_cost = cost;
                best_mode = mode_u8;
                best_pred = pred;
            }
        }
        modes[blk8] = best_mode;
        total_cost = total_cost.saturating_add(best_cost);
        let mut diff = [0i16; 64];
        for r in 0..8 {
            let src_row = &src.y[(py + r) * src_stride + px..(py + r) * src_stride + px + 8];
            let pred_row = &best_pred[r * 8..r * 8 + 8];
            for (c, (&s, &p)) in src_row.iter().zip(pred_row.iter()).enumerate() {
                diff[r * 8 + c] = i16::from(s) - i16::from(p);
            }
        }
        let fwd = forward_8x8(&diff);
        let q = quant_8x8(&fwd, qp, true, &FLAT_SCALING_8X8);
        luma_q[blk8] = q;
        for (r, row) in best_pred.as_chunks::<8>().0.iter().enumerate() {
            let off = (oy + r) * 16 + ox;
            recon_y[off..off + 8].copy_from_slice(row);
        }
        if q.iter().any(|&v| v != 0) {
            cbp_luma |= 1 << blk8;
            let dq = dequant_8x8(&q, qp, &FLAT_SCALING_8X8);
            let res = inverse_8x8(&dq);
            add_residual_8x8(&mut recon_y[oy * 16 + ox..], 16, &res);
        }
    }
    Intra8x8Prep {
        modes,
        luma_q,
        cbp_luma,
        recon_y,
        total_cost,
    }
}
pub(crate) fn recon_intra_8x8_mb(
    recon: &mut FrameBuf,
    state: &mut EncState,
    mb_x: usize,
    mb_y: usize,
    i8x8: &Intra8x8Prep,
    pred_u: &[u8; 64],
    pred_v: &[u8; 64],
    chroma_mode: IntraChromaMode,
    cbp_chroma: u8,
) {
    copy_mb_planes(recon, mb_x, mb_y, &i8x8.recon_y, pred_u, pred_v);
    let mb_addr = mb_y * state.mb_w + mb_x;
    state.mb_is_intra[mb_addr] = true;
    state.mb_is_i_nxn[mb_addr] = true;
    state.mb_transform_8x8[mb_addr] = true;
    state.mb_skip[mb_addr] = false;
    state.mb_is_direct[mb_addr] = false;
    state.mb_cbp[mb_addr] = (cbp_chroma << 4) | i8x8.cbp_luma;
    state.intra_chroma_mode[mb_addr] = chroma_mode as u8;
    state.cbf_luma_dc[mb_addr] = false;
    for blk8 in 0..4usize {
        let coded = (i8x8.cbp_luma & (1 << blk8)) != 0;
        let bx0 = mb_x * 4 + (blk8 & 1) * 2;
        let by0 = mb_y * 4 + (blk8 >> 1) * 2;
        for dy in 0..2 {
            for dx in 0..2 {
                let idx = state.b4_idx(bx0 + dx, by0 + dy);
                state.intra_4x4_mode[idx] = i8x8.modes[blk8];
                state.cbf_luma_ac[idx] = coded;
                state.nz_luma[idx] = u8::from(coded);
                state.clear_block_motion(idx);
                state.deblock_info[idx] = BlockDeblockInfo {
                    is_intra: true,
                    has_nz_coeff: coded,
                    ref_poc: [None, None],
                    mv: [[0, 0], [0, 0]],
                };
            }
        }
    }
}
