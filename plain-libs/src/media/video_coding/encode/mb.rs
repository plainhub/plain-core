// Adapted from h264r-encoder 0.2.0 for in-process video conversion (see SOURCE.json).
use crate::media::video_coding::avc::deblock::{
    BlockDeblockInfo, compute_bs, deblock_chroma_edge_h, deblock_chroma_edge_v,
    deblock_luma_edge_h, deblock_luma_edge_v,
};
use crate::media::video_coding::avc::frame::FrameBuf;
use crate::media::video_coding::avc::inter::{mc_chroma, mc_luma};
use crate::media::video_coding::avc::intra::chroma::{IntraChromaRef, predict_chroma_8x8};
use crate::media::video_coding::avc::intra::pred16::{Intra16x16Ref, predict_16x16};
use crate::media::video_coding::avc::intra::{Intra16x16Mode, IntraChromaMode};
use crate::media::video_coding::avc::params::Pps;
use crate::media::video_coding::avc::tables::scan::{
    BLOCK_4X4_XY, FLAT_SCALING_4X4, ZIGZAG_4X4, chroma_qp,
};
use crate::media::video_coding::avc::transform::dct4::{
    add_residual_4x4, forward_4x4, inverse_4x4,
};
use crate::media::video_coding::avc::transform::hadamard::{
    forward_hadamard_4x4, hadamard_2x2, inverse_hadamard_4x4,
};
use crate::media::video_coding::avc::transform::quant::{
    dequant_4x4, dequant_chroma_dc_2x2, dequant_luma_dc_4x4, quant_4x4, quant_chroma_dc_2x2,
    quant_luma_dc_4x4,
};
use crate::media::video_coding::encode::cost::{satd_8x8, satd_16x16};
use crate::media::video_coding::encode::encoder::EncState;
pub(crate) type ChromaQuant = ([i32; 4], [[i32; 16]; 4], [i32; 4], [[i32; 16]; 4], u8);
pub(crate) struct Intra16x16Prep {
    pub(crate) pred_mode: Intra16x16Mode,
    pub(crate) chroma_mode: IntraChromaMode,
    pub(crate) pred_y: [u8; 256],
    pub(crate) pred_u: [u8; 64],
    pub(crate) pred_v: [u8; 64],
    pub(crate) dc_q: [i32; 16],
    pub(crate) ac_q: [[i32; 16]; 16],
    pub(crate) has_luma_ac: bool,
    pub(crate) luma_satd: u32,
    pub(crate) chroma: ChromaQuant,
}
pub(crate) struct InterPPrep {
    pub(crate) mv: [i16; 2],
    pub(crate) mvp: [i16; 2],
    pub(crate) skip_mv: [i16; 2],
    pub(crate) pred_y: [u8; 256],
    pub(crate) pred_u: [u8; 64],
    pub(crate) pred_v: [u8; 64],
    pub(crate) luma_q: [[i32; 16]; 16],
    pub(crate) cbp_luma: u8,
    pub(crate) chroma: ChromaQuant,
}
pub(crate) fn copy_mb_planes(
    recon: &mut FrameBuf,
    mb_x: usize,
    mb_y: usize,
    y_blk: &[u8; 256],
    u_blk: &[u8; 64],
    v_blk: &[u8; 64],
) {
    let y_stride = recon.y_stride();
    let c_stride = recon.c_stride();
    let px = mb_x * 16;
    let py = mb_y * 16;
    let cx = mb_x * 8;
    let cy = mb_y * 8;
    for row in 0..16 {
        let off = (py + row) * y_stride + px;
        recon.y[off..off + 16].copy_from_slice(&y_blk[row * 16..row * 16 + 16]);
    }
    for row in 0..8 {
        let off = (cy + row) * c_stride + cx;
        recon.u[off..off + 8].copy_from_slice(&u_blk[row * 8..row * 8 + 8]);
        recon.v[off..off + 8].copy_from_slice(&v_blk[row * 8..row * 8 + 8]);
    }
}
pub(crate) fn zigzag_scan<const N: usize>(coeffs: &[i32; 16], offset: usize) -> [i32; N] {
    let mut scan = [0i32; N];
    for (k, slot) in scan.iter_mut().enumerate() {
        *slot = coeffs[usize::from(ZIGZAG_4X4[k + offset])];
    }
    scan
}
fn p_skip_mv(state: &EncState, mb_x: usize, mb_y: usize, mvp: [i16; 2]) -> [i16; 2] {
    let bx = mb_x * 4;
    let by = mb_y * 4;
    let zero_a = bx == 0 || {
        let i = state.b4_idx(bx - 1, by);
        state.ref_idx_l0[i] == 0 && state.mv_l0[i] == [0, 0]
    };
    let zero_b = by == 0 || {
        let i = state.b4_idx(bx, by - 1);
        state.ref_idx_l0[i] == 0 && state.mv_l0[i] == [0, 0]
    };
    if zero_a || zero_b { [0, 0] } else { mvp }
}
pub(crate) fn quant_inter_luma_mb(
    src: &FrameBuf,
    pred_y: &[u8; 256],
    mb_x: usize,
    mb_y: usize,
    qp: u8,
) -> ([[i32; 16]; 16], u8) {
    let y_stride = src.y_stride();
    let mut luma_q = [[0i32; 16]; 16];
    let mut cbp_luma = 0u8;
    for (blk_idx, &(ox, oy)) in BLOCK_4X4_XY.iter().enumerate() {
        let mut diff = [0i16; 16];
        for r in 0..4 {
            for c in 0..4 {
                let s = src.y[(mb_y * 16 + usize::from(oy) + r) * y_stride
                    + mb_x * 16
                    + usize::from(ox)
                    + c];
                let p = pred_y[(usize::from(oy) + r) * 16 + usize::from(ox) + c];
                diff[r * 4 + c] = i16::from(s) - i16::from(p);
            }
        }
        let fwd = forward_4x4(&diff);
        let q = quant_4x4(&fwd, qp, false, &FLAT_SCALING_4X4);
        if q.iter().any(|&v| v != 0) {
            cbp_luma |= 1 << (blk_idx / 4);
        }
        luma_q[blk_idx] = q;
    }
    (luma_q, cbp_luma)
}
pub(crate) fn prepare_p_mb(
    src: &FrameBuf,
    ref_pic: &FrameBuf,
    state: &EncState,
    mb_x: usize,
    mb_y: usize,
    mv: [i16; 2],
    qp: u8,
    qp_c: u8,
) -> InterPPrep {
    let mvp = state.mvp_16x16(mb_x, mb_y);
    let mut pred_y = [0u8; 256];
    let mut pred_u = [0u8; 64];
    let mut pred_v = [0u8; 64];
    mc_luma(
        &ref_pic.y,
        ref_pic.y_stride(),
        ref_pic.coded_width,
        ref_pic.coded_height,
        (mb_x * 16) as i32 * 4 + i32::from(mv[0]),
        (mb_y * 16) as i32 * 4 + i32::from(mv[1]),
        16,
        16,
        &mut pred_y,
        16,
    );
    mc_chroma(
        &ref_pic.u,
        ref_pic.c_stride(),
        ref_pic.coded_width / 2,
        ref_pic.coded_height / 2,
        (mb_x * 8) as i32 * 8 + i32::from(mv[0]),
        (mb_y * 8) as i32 * 8 + i32::from(mv[1]),
        8,
        8,
        &mut pred_u,
        8,
    );
    mc_chroma(
        &ref_pic.v,
        ref_pic.c_stride(),
        ref_pic.coded_width / 2,
        ref_pic.coded_height / 2,
        (mb_x * 8) as i32 * 8 + i32::from(mv[0]),
        (mb_y * 8) as i32 * 8 + i32::from(mv[1]),
        8,
        8,
        &mut pred_v,
        8,
    );
    let (luma_q, cbp_luma) = quant_inter_luma_mb(src, &pred_y, mb_x, mb_y, qp);
    let chroma = quant_chroma_mb(src, &pred_u, &pred_v, mb_x, mb_y, qp_c, false);
    let skip_mv = p_skip_mv(state, mb_x, mb_y, mvp);
    InterPPrep {
        mv,
        mvp,
        skip_mv,
        pred_y,
        pred_u,
        pred_v,
        luma_q,
        cbp_luma,
        chroma,
    }
}
pub(crate) fn recon_p_skip_mb(
    recon: &mut FrameBuf,
    state: &mut EncState,
    mb_x: usize,
    mb_y: usize,
    prep: &InterPPrep,
) {
    let mb_addr = mb_y * state.mb_w + mb_x;
    copy_mb_planes(recon, mb_x, mb_y, &prep.pred_y, &prep.pred_u, &prep.pred_v);
    state.mb_skip[mb_addr] = true;
    state.mb_is_intra[mb_addr] = false;
    state.mb_is_i_nxn[mb_addr] = false;
    state.mb_transform_8x8[mb_addr] = false;
    state.mb_cbp[mb_addr] = 0;
    state.cbf_luma_dc[mb_addr] = false;
    state.cbf_cb_dc[mb_addr] = false;
    state.cbf_cr_dc[mb_addr] = false;
    state.prev_qp_delta_nz = false;
    for dy in 0..4 {
        for dx in 0..4 {
            let idx = state.b4_idx(mb_x * 4 + dx, mb_y * 4 + dy);
            state.nz_luma[idx] = 0;
            state.cbf_luma_ac[idx] = false;
            state.mv_l0[idx] = prep.skip_mv;
            state.mvd_l0[idx] = [0, 0];
            state.ref_idx_l0[idx] = 0;
            state.deblock_info[idx] = BlockDeblockInfo {
                is_intra: false,
                has_nz_coeff: false,
                ref_poc: [Some(0), None],
                mv: [prep.skip_mv, [0, 0]],
            };
        }
    }
    for dy in 0..2 {
        for dx in 0..2 {
            let bc = state.bc_idx(mb_x * 2 + dx, mb_y * 2 + dy);
            state.nz_cb[bc] = 0;
            state.nz_cr[bc] = 0;
            state.cbf_cb_ac[bc] = false;
            state.cbf_cr_ac[bc] = false;
        }
    }
}
pub(crate) fn recon_p_16x16_luma(
    recon: &mut FrameBuf,
    state: &mut EncState,
    mb_x: usize,
    mb_y: usize,
    qp: u8,
    prep: &InterPPrep,
    tc_luma: &[u8; 16],
) {
    let mb_addr = mb_y * state.mb_w + mb_x;
    state.mb_is_intra[mb_addr] = false;
    state.mb_is_i_nxn[mb_addr] = false;
    state.mb_skip[mb_addr] = false;
    state.mb_transform_8x8[mb_addr] = false;
    let y_stride = recon.y_stride();
    copy_mb_planes(recon, mb_x, mb_y, &prep.pred_y, &prep.pred_u, &prep.pred_v);
    for (blk_idx, &(ox, oy)) in BLOCK_4X4_XY.iter().enumerate() {
        let bx = mb_x * 4 + usize::from(ox / 4);
        let by = mb_y * 4 + usize::from(oy / 4);
        let idx = state.b4_idx(bx, by);
        let tc = tc_luma[blk_idx];
        let blk8 = blk_idx / 4;
        if (prep.cbp_luma & (1 << blk8)) != 0 && tc > 0 {
            let dq = dequant_4x4(&prep.luma_q[blk_idx], qp, &FLAT_SCALING_4X4);
            let res = inverse_4x4(&dq);
            let px = mb_x * 16 + usize::from(ox);
            let py = mb_y * 16 + usize::from(oy);
            add_residual_4x4(&mut recon.y[py * y_stride + px..], y_stride, &res);
        }
        state.nz_luma[idx] = tc;
        state.mv_l0[idx] = prep.mv;
        state.ref_idx_l0[idx] = 0;
        state.deblock_info[idx] = BlockDeblockInfo {
            is_intra: false,
            has_nz_coeff: tc > 0,
            ref_poc: [Some(0), None],
            mv: [prep.mv, [0, 0]],
        };
    }
}
pub(crate) fn prepare_intra_16x16_mb(
    src: &FrameBuf,
    recon: &FrameBuf,
    mb_x: usize,
    mb_y: usize,
    qp: u8,
    qp_c: u8,
) -> Intra16x16Prep {
    let y_stride = recon.y_stride();
    let c_stride = recon.c_stride();
    let px = mb_x * 16;
    let py = mb_y * 16;
    let ref16 = gather_intra_16x16_ref(&recon.y, y_stride, px, py);
    let mut best_mode = Intra16x16Mode::Dc;
    let mut best_pred = [0u8; 256];
    let mut best_satd = u32::MAX;
    for mode in [
        Intra16x16Mode::Dc,
        Intra16x16Mode::Vertical,
        Intra16x16Mode::Horizontal,
        Intra16x16Mode::Plane,
    ] {
        if (mode == Intra16x16Mode::Vertical && !ref16.has_top)
            || (mode == Intra16x16Mode::Horizontal && !ref16.has_left)
            || (mode == Intra16x16Mode::Plane && (!ref16.has_top || !ref16.has_left))
        {
            continue;
        }
        let mut pred = [0u8; 256];
        predict_16x16(mode, &ref16, &mut pred, 16);
        let cost = satd_16x16(&src.y[py * y_stride + px..], y_stride, &pred, 16);
        if cost < best_satd {
            best_satd = cost;
            best_mode = mode;
            best_pred = pred;
        }
    }
    let cx = mb_x * 8;
    let cy = mb_y * 8;
    let ref_u = gather_intra_chroma_ref(&recon.u, c_stride, cx, cy);
    let ref_v = gather_intra_chroma_ref(&recon.v, c_stride, cx, cy);
    let mut best_cmode = IntraChromaMode::Dc;
    let mut best_pu = [0u8; 64];
    let mut best_pv = [0u8; 64];
    let mut best_csatd = u32::MAX;
    for cmode in [
        IntraChromaMode::Dc,
        IntraChromaMode::Horizontal,
        IntraChromaMode::Vertical,
        IntraChromaMode::Plane,
    ] {
        if (cmode == IntraChromaMode::Vertical && !ref_u.has_top)
            || (cmode == IntraChromaMode::Horizontal && !ref_u.has_left)
            || (cmode == IntraChromaMode::Plane && (!ref_u.has_top || !ref_u.has_left))
        {
            continue;
        }
        let mut pu = [0u8; 64];
        let mut pv = [0u8; 64];
        predict_chroma_8x8(cmode, &ref_u, &mut pu, 8);
        predict_chroma_8x8(cmode, &ref_v, &mut pv, 8);
        let cost = satd_8x8(&src.u[cy * c_stride + cx..], c_stride, &pu, 8)
            + satd_8x8(&src.v[cy * c_stride + cx..], c_stride, &pv, 8);
        if cost < best_csatd {
            best_csatd = cost;
            best_cmode = cmode;
            best_pu = pu;
            best_pv = pv;
        }
    }
    let mut dc_in = [0i32; 16];
    let mut ac_q = [[0i32; 16]; 16];
    let mut has_luma_ac = false;
    for (blk_idx, &(ox, oy)) in BLOCK_4X4_XY.iter().enumerate() {
        let mut diff = [0i16; 16];
        for r in 0..4 {
            for c in 0..4 {
                let s = src.y[(py + usize::from(oy) + r) * y_stride + px + usize::from(ox) + c];
                let p = best_pred[(usize::from(oy) + r) * 16 + usize::from(ox) + c];
                diff[r * 4 + c] = i16::from(s) - i16::from(p);
            }
        }
        let fwd = forward_4x4(&diff);
        let dc_pos = usize::from(oy / 4) * 4 + usize::from(ox / 4);
        dc_in[dc_pos] = fwd[0];
        let mut q = quant_4x4(&fwd, qp, true, &FLAT_SCALING_4X4);
        q[0] = 0;
        if q.iter().any(|&v| v != 0) {
            has_luma_ac = true;
        }
        ac_q[blk_idx] = q;
    }
    let dc_had = forward_hadamard_4x4(&dc_in);
    let dc_q = quant_luma_dc_4x4(&dc_had, qp, 16);
    let chroma = quant_chroma_mb(src, &best_pu, &best_pv, mb_x, mb_y, qp_c, true);
    Intra16x16Prep {
        pred_mode: best_mode,
        chroma_mode: best_cmode,
        pred_y: best_pred,
        pred_u: best_pu,
        pred_v: best_pv,
        dc_q,
        ac_q,
        has_luma_ac,
        luma_satd: best_satd,
        chroma,
    }
}
pub(crate) fn recon_intra_16x16_luma(
    recon: &mut FrameBuf,
    state: &mut EncState,
    mb_x: usize,
    mb_y: usize,
    qp: u8,
    prep: &Intra16x16Prep,
    tc_ac: &[u8; 16],
) {
    let mb_addr = mb_y * state.mb_w + mb_x;
    state.mb_is_direct[mb_addr] = false;
    let y_stride = recon.y_stride();
    let px = mb_x * 16;
    let py = mb_y * 16;
    let dc_inv_had = inverse_hadamard_4x4(&prep.dc_q);
    let dc_dq = dequant_luma_dc_4x4(&dc_inv_had, qp, 16);
    copy_mb_planes(recon, mb_x, mb_y, &prep.pred_y, &prep.pred_u, &prep.pred_v);
    for (blk_idx, &(ox, oy)) in BLOCK_4X4_XY.iter().enumerate() {
        let bx = mb_x * 4 + usize::from(ox / 4);
        let by = mb_y * 4 + usize::from(oy / 4);
        let dc_pos = usize::from(oy / 4) * 4 + usize::from(ox / 4);
        let tc = tc_ac[blk_idx];
        let idx = state.b4_idx(bx, by);
        state.intra_4x4_mode[idx] = 2;
        state.nz_luma[idx] = tc;
        state.deblock_info[idx] = BlockDeblockInfo {
            is_intra: true,
            has_nz_coeff: tc > 0 || dc_dq[dc_pos] != 0,
            ref_poc: [None, None],
            mv: [[0, 0], [0, 0]],
        };
        state.clear_block_motion(idx);
        let mut dq = dequant_4x4(&prep.ac_q[blk_idx], qp, &FLAT_SCALING_4X4);
        dq[0] = dc_dq[dc_pos];
        let res = inverse_4x4(&dq);
        add_residual_4x4(
            &mut recon.y[(py + usize::from(oy)) * y_stride + px + usize::from(ox)..],
            y_stride,
            &res,
        );
    }
}
pub(crate) fn quant_chroma_mb(
    src: &FrameBuf,
    pred_u: &[u8; 64],
    pred_v: &[u8; 64],
    mb_x: usize,
    mb_y: usize,
    qp_c: u8,
    is_intra: bool,
) -> ChromaQuant {
    let c_stride = src.c_stride();
    let cx = mb_x * 8;
    let cy = mb_y * 8;
    let mut u_dc = [0i32; 4];
    let mut v_dc = [0i32; 4];
    let mut u_ac = [[0i32; 16]; 4];
    let mut v_ac = [[0i32; 16]; 4];
    let mut has_ac = false;
    for blk in 0..4usize {
        let ox = (blk & 1) * 4;
        let oy = (blk >> 1) * 4;
        let mut du = [0i16; 16];
        let mut dv = [0i16; 16];
        for r in 0..4 {
            for c in 0..4 {
                du[r * 4 + c] = i16::from(src.u[(cy + oy + r) * c_stride + cx + ox + c])
                    - i16::from(pred_u[(oy + r) * 8 + ox + c]);
                dv[r * 4 + c] = i16::from(src.v[(cy + oy + r) * c_stride + cx + ox + c])
                    - i16::from(pred_v[(oy + r) * 8 + ox + c]);
            }
        }
        let fu = forward_4x4(&du);
        let fv = forward_4x4(&dv);
        u_dc[blk] = fu[0];
        v_dc[blk] = fv[0];
        let mut qu = quant_4x4(&fu, qp_c, is_intra, &FLAT_SCALING_4X4);
        let mut qv = quant_4x4(&fv, qp_c, is_intra, &FLAT_SCALING_4X4);
        qu[0] = 0;
        qv[0] = 0;
        if qu.iter().any(|&x| x != 0) || qv.iter().any(|&x| x != 0) {
            has_ac = true;
        }
        u_ac[blk] = qu;
        v_ac[blk] = qv;
    }
    let u_dc_q = quant_chroma_dc_2x2(&hadamard_2x2(&u_dc), qp_c, is_intra, 16);
    let v_dc_q = quant_chroma_dc_2x2(&hadamard_2x2(&v_dc), qp_c, is_intra, 16);
    let has_dc = u_dc_q.iter().any(|&x| x != 0) || v_dc_q.iter().any(|&x| x != 0);
    let cbp_chroma = if has_ac {
        2
    } else if has_dc {
        1
    } else {
        0
    };
    (u_dc_q, u_ac, v_dc_q, v_ac, cbp_chroma)
}
pub(crate) fn recon_chroma_blocks(
    recon: &mut FrameBuf,
    state: &mut EncState,
    mb_x: usize,
    mb_y: usize,
    qp_c: u8,
    chroma: &ChromaQuant,
    tc_u: &[u8; 4],
    tc_v: &[u8; 4],
) {
    let (u_dc_q, u_ac_q, v_dc_q, v_ac_q, cbp_chroma) = chroma;
    if *cbp_chroma == 0 {
        for blk in 0..4usize {
            let bc = state.bc_idx(mb_x * 2 + (blk & 1), mb_y * 2 + (blk >> 1));
            state.nz_cb[bc] = 0;
            state.nz_cr[bc] = 0;
        }
        return;
    }
    let c_stride = recon.c_stride();
    let u_dc_dq = dequant_chroma_dc_2x2(&hadamard_2x2(u_dc_q), qp_c, 16);
    let v_dc_dq = dequant_chroma_dc_2x2(&hadamard_2x2(v_dc_q), qp_c, 16);
    for is_cr in [false, true] {
        let dc_dq = if is_cr { &v_dc_dq } else { &u_dc_dq };
        let ac_q = if is_cr { v_ac_q } else { u_ac_q };
        let tc_arr = if is_cr { tc_v } else { tc_u };
        for (blk, &dc_val) in dc_dq.iter().enumerate() {
            let bx = mb_x * 2 + (blk & 1);
            let by = mb_y * 2 + (blk >> 1);
            let tc = tc_arr[blk];
            let bc = state.bc_idx(bx, by);
            if is_cr {
                state.nz_cr[bc] = tc;
            } else {
                state.nz_cb[bc] = tc;
            }
            if tc > 0 || dc_val != 0 {
                let mut dq = dequant_4x4(&ac_q[blk], qp_c, &FLAT_SCALING_4X4);
                dq[0] = dc_val;
                let res = inverse_4x4(&dq);
                let px = bx * 4;
                let py = by * 4;
                let plane = if is_cr { &mut recon.v } else { &mut recon.u };
                add_residual_4x4(&mut plane[py * c_stride + px..], c_stride, &res);
            }
        }
    }
}
pub(crate) fn deblock_recon(frame: &mut FrameBuf, state: &EncState, pps: &Pps, qp: u8) {
    let y_stride = frame.y_stride();
    let c_stride = frame.c_stride();
    let qp_cb = chroma_qp(qp, pps.chroma_qp_index_offset);
    let qp_cr = chroma_qp(qp, pps.second_chroma_qp_index_offset);
    for mb_y in 0..state.mb_h {
        for mb_x in 0..state.mb_w {
            let mb_addr = mb_y * state.mb_w + mb_x;
            for ex in 0..4usize {
                let bx = mb_x * 4 + ex;
                if bx == 0 || ((ex & 1) != 0 && state.mb_transform_8x8[mb_addr]) {
                    continue;
                }
                let is_mb_edge = ex == 0;
                for ey in 0..4usize {
                    let by = mb_y * 4 + ey;
                    let bs = compute_bs(
                        &state.deblock_info[state.b4_idx(bx - 1, by)],
                        &state.deblock_info[state.b4_idx(bx, by)],
                        is_mb_edge,
                    );
                    deblock_luma_edge_v(&mut frame.y, y_stride, bx * 4, by * 4, bs, qp, 0, 0);
                    if (ex & 1) == 0 {
                        deblock_chroma_edge_v(
                            &mut frame.u,
                            c_stride,
                            bx * 2,
                            by * 2,
                            bs,
                            qp_cb,
                            0,
                            0,
                        );
                        deblock_chroma_edge_v(
                            &mut frame.v,
                            c_stride,
                            bx * 2,
                            by * 2,
                            bs,
                            qp_cr,
                            0,
                            0,
                        );
                    }
                }
            }
            for ey in 0..4usize {
                let by = mb_y * 4 + ey;
                if by == 0 || ((ey & 1) != 0 && state.mb_transform_8x8[mb_addr]) {
                    continue;
                }
                let is_mb_edge = ey == 0;
                for ex in 0..4usize {
                    let bx = mb_x * 4 + ex;
                    let bs = compute_bs(
                        &state.deblock_info[state.b4_idx(bx, by - 1)],
                        &state.deblock_info[state.b4_idx(bx, by)],
                        is_mb_edge,
                    );
                    deblock_luma_edge_h(&mut frame.y, y_stride, bx * 4, by * 4, bs, qp, 0, 0);
                    if (ey & 1) == 0 {
                        deblock_chroma_edge_h(
                            &mut frame.u,
                            c_stride,
                            bx * 2,
                            by * 2,
                            bs,
                            qp_cb,
                            0,
                            0,
                        );
                        deblock_chroma_edge_h(
                            &mut frame.v,
                            c_stride,
                            bx * 2,
                            by * 2,
                            bs,
                            qp_cr,
                            0,
                            0,
                        );
                    }
                }
            }
        }
    }
}
fn gather_intra_16x16_ref(y: &[u8], stride: usize, px: usize, py: usize) -> Intra16x16Ref {
    let has_top = py > 0;
    let has_left = px > 0;
    let mut top = [128u8; 16];
    let mut left = [128u8; 16];
    if has_top {
        top.copy_from_slice(&y[(py - 1) * stride + px..(py - 1) * stride + px + 16]);
    }
    if has_left {
        for (i, slot) in left.iter_mut().enumerate() {
            *slot = y[(py + i) * stride + px - 1];
        }
    }
    let top_left = if has_top && has_left {
        y[(py - 1) * stride + px - 1]
    } else {
        128
    };
    Intra16x16Ref {
        top,
        left,
        top_left,
        has_top,
        has_left,
    }
}
fn gather_intra_chroma_ref(c: &[u8], stride: usize, cx: usize, cy: usize) -> IntraChromaRef {
    let has_top = cy > 0;
    let has_left = cx > 0;
    let mut top = [128u8; 8];
    let mut left = [128u8; 8];
    if has_top {
        top.copy_from_slice(&c[(cy - 1) * stride + cx..(cy - 1) * stride + cx + 8]);
    }
    if has_left {
        for (i, slot) in left.iter_mut().enumerate() {
            *slot = c[(cy + i) * stride + cx - 1];
        }
    }
    let top_left = if has_top && has_left {
        c[(cy - 1) * stride + cx - 1]
    } else {
        128
    };
    IntraChromaRef {
        top,
        left,
        top_left,
        has_top,
        has_left,
    }
}
