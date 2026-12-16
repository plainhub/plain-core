// Adapted from h264r-encoder 0.2.0 for in-process video conversion (see SOURCE.json).
use super::CabacSliceKind;
use super::residual::{
    BlockCat, encode_and_recon_chroma_cabac, encode_cabac_block, encode_cbp_cabac,
    encode_luma_4x4_blocks_cabac, encode_use_8x8_cabac, zigzag_scan_nz,
};
use crate::media::video_coding::avc::frame::FrameBuf;
use crate::media::video_coding::avc::params::Pps;
use crate::media::video_coding::avc::tables::scan::{BLOCK_4X4_XY, ZIGZAG_8X8};
use crate::media::video_coding::encode::cabac_write::CabacEncoder;

use crate::media::video_coding::encode::cost::lambda_motion;
use crate::media::video_coding::encode::encoder::EncState;
use crate::media::video_coding::encode::intra4x4::{
    Intra4x4Prep, intra_4x4_mpm, prepare_intra_4x4_mb, recon_intra_4x4_mb,
};
use crate::media::video_coding::encode::intra8x8::{
    Intra8x8Prep, intra_8x8_mpm, prepare_intra_8x8_mb, recon_intra_8x8_mb,
};
use crate::media::video_coding::encode::mb::{
    Intra16x16Prep, prepare_intra_16x16_mb, recon_intra_16x16_luma, zigzag_scan,
};
pub(crate) struct IntraCandidates {
    i16x16: Intra16x16Prep,
    i4x4: Option<Intra4x4Prep>,
    i8x8: Option<Intra8x8Prep>,
    i16_cost: u32,
    i4_cost: u32,
    i8_cost: u32,
}
impl IntraCandidates {
    pub(crate) fn prepare(
        src: &FrameBuf,
        recon: &FrameBuf,
        state: &EncState,
        pps: &Pps,
        mb_x: usize,
        mb_y: usize,
        qp: u8,
        qp_c: u8,
        slice_kind: CabacSliceKind,
    ) -> Self {
        let i16x16 = prepare_intra_16x16_mb(src, recon, mb_x, mb_y, qp, qp_c);
        let (i16_pen, inxn_pen) = match slice_kind {
            CabacSliceKind::I => (0, 0),
            CabacSliceKind::P => {
                let lambda = lambda_motion(qp);
                (lambda.saturating_mul(6), lambda.saturating_mul(4))
            }
        };
        let i16_cost = i16x16.luma_satd.saturating_add(i16_pen);
        let (i4x4, i8x8, i4_cost, i8_cost) = {
            let i4 = prepare_intra_4x4_mb(src, recon, state, mb_x, mb_y, qp);
            let i8 = pps
                .transform_8x8_mode_flag
                .then(|| prepare_intra_8x8_mb(src, recon, state, mb_x, mb_y, qp));
            let c4 = i4.total_cost.saturating_add(inxn_pen);
            let c8 = i8
                .as_ref()
                .map_or(u32::MAX, |p8| p8.total_cost.saturating_add(inxn_pen));
            (Some(i4), i8, c4, c8)
        };
        Self {
            i16x16,
            i4x4,
            i8x8,
            i16_cost,
            i4_cost,
            i8_cost,
        }
    }
    pub(crate) fn best_cost(&self) -> u32 {
        self.i16_cost.min(self.i4_cost).min(self.i8_cost)
    }
}
pub(crate) fn encode_best_intra_mb_cabac(
    cabac: &mut CabacEncoder,
    recon: &mut FrameBuf,
    state: &mut EncState,
    mb_x: usize,
    mb_y: usize,
    qp: u8,
    qp_c: u8,
    pps: &Pps,
    slice_kind: CabacSliceKind,
    cand: &IntraCandidates,
) {
    if let Some(ref p8) = cand.i8x8
        && cand.i8_cost <= cand.i4_cost
        && cand.i8_cost < cand.i16_cost
    {
        encode_i8x8_mb_cabac(
            cabac,
            recon,
            state,
            mb_x,
            mb_y,
            qp_c,
            slice_kind,
            p8,
            &cand.i16x16,
        );
    } else if let Some(ref p4) = cand.i4x4
        && cand.i4_cost < cand.i16_cost
    {
        encode_i4x4_mb_cabac(
            cabac,
            recon,
            state,
            mb_x,
            mb_y,
            qp_c,
            pps,
            slice_kind,
            p4,
            &cand.i16x16,
        );
    } else {
        encode_i16x16_mb_cabac(
            cabac,
            recon,
            state,
            mb_x,
            mb_y,
            qp,
            qp_c,
            slice_kind,
            &cand.i16x16,
        );
    }
}
fn encode_intra_chroma_pred_mode_cabac(
    cabac: &mut CabacEncoder,
    state: &mut EncState,
    mb_x: usize,
    mb_y: usize,
    cm: u8,
) {
    let mb_addr = mb_y * state.mb_w + mb_x;
    let ca = usize::from(
        mb_x > 0 && state.mb_is_intra[mb_addr - 1] && state.intra_chroma_mode[mb_addr - 1] != 0,
    );
    let cb = usize::from(
        mb_y > 0
            && state.mb_is_intra[mb_addr - state.mb_w]
            && state.intra_chroma_mode[mb_addr - state.mb_w] != 0,
    );
    cabac.encode_tu(
        u32::from(cm),
        3,
        |bin| {
            if bin == 0 { 64 + ca + cb } else { 67 }
        },
    );
    state.intra_chroma_mode[mb_addr] = cm;
}
fn encode_intra_nxn_mode_cabac(cabac: &mut CabacEncoder, mode: u8, mpm: u8) {
    if mode == mpm {
        cabac.encode_decision(68, 1);
    } else {
        cabac.encode_decision(68, 0);
        let rem = if mode < mpm { mode } else { mode - 1 };
        cabac.encode_fl(u32::from(rem), 3, 69);
    }
}
fn encode_i_mb_type_prefix(
    cabac: &mut CabacEncoder,
    state: &EncState,
    mb_x: usize,
    mb_y: usize,
    mb_addr: usize,
    bin: u8,
) {
    let ctx_a = usize::from(mb_x > 0 && !state.mb_is_i_nxn[mb_addr - 1]);
    let ctx_b = usize::from(mb_y > 0 && !state.mb_is_i_nxn[mb_addr - state.mb_w]);
    cabac.encode_decision(3 + ctx_a + ctx_b, bin);
}
fn encode_i_nxn_mb_type_cabac(
    cabac: &mut CabacEncoder,
    state: &EncState,
    mb_x: usize,
    mb_y: usize,
    mb_addr: usize,
    slice_kind: CabacSliceKind,
) {
    match slice_kind {
        CabacSliceKind::I => encode_i_mb_type_prefix(cabac, state, mb_x, mb_y, mb_addr, 0),
        CabacSliceKind::P => {
            cabac.encode_decision(14, 1);
            cabac.encode_decision(17, 0);
        }
    }
}
fn encode_i16x16_mb_type_cabac(
    cabac: &mut CabacEncoder,
    state: &EncState,
    mb_x: usize,
    mb_y: usize,
    mb_addr: usize,
    slice_kind: CabacSliceKind,
    has_luma_ac: bool,
    cbp_chroma: u8,
    pred_mode: u8,
) {
    let (luma_c, c0, c1, pm1, pm0) = match slice_kind {
        CabacSliceKind::I => {
            encode_i_mb_type_prefix(cabac, state, mb_x, mb_y, mb_addr, 1);
            (6usize, 7usize, 8usize, 9usize, 10usize)
        }
        CabacSliceKind::P => {
            cabac.encode_decision(14, 1);
            cabac.encode_decision(17, 1);
            (18, 19, 19, 20, 20)
        }
    };
    cabac.encode_terminate(0);
    cabac.encode_decision(luma_c, u8::from(has_luma_ac));
    cabac.encode_decision(c0, u8::from(cbp_chroma > 0));
    if cbp_chroma > 0 {
        cabac.encode_decision(c1, u8::from(cbp_chroma == 2));
    }
    cabac.encode_decision(pm1, (pred_mode >> 1) & 1);
    cabac.encode_decision(pm0, pred_mode & 1);
}
fn encode_i8x8_mb_cabac(
    cabac: &mut CabacEncoder,
    recon: &mut FrameBuf,
    state: &mut EncState,
    mb_x: usize,
    mb_y: usize,
    qp_c: u8,
    slice_kind: CabacSliceKind,
    i8x8: &Intra8x8Prep,
    i16x16: &Intra16x16Prep,
) {
    let mb_addr = mb_y * state.mb_w + mb_x;
    let cbp_luma = i8x8.cbp_luma;
    let cbp_chroma = i16x16.chroma.4;
    state.mb_is_intra[mb_addr] = true;
    state.mb_is_i_nxn[mb_addr] = true;
    state.mb_skip[mb_addr] = false;
    state.mb_is_direct[mb_addr] = false;
    state.cbf_luma_dc[mb_addr] = false;
    encode_i_nxn_mb_type_cabac(cabac, state, mb_x, mb_y, mb_addr, slice_kind);
    encode_use_8x8_cabac(cabac, state, mb_x, mb_y, true);
    for blk8 in 0..4usize {
        let mpm = intra_8x8_mpm(state, &i8x8.modes, mb_x, mb_y, blk8);
        encode_intra_nxn_mode_cabac(cabac, i8x8.modes[blk8], mpm);
    }
    encode_intra_chroma_pred_mode_cabac(cabac, state, mb_x, mb_y, i16x16.chroma_mode as u8);
    encode_cbp_cabac(cabac, state, mb_x, mb_y, cbp_luma, cbp_chroma);
    if cbp_luma != 0 || cbp_chroma != 0 {
        cabac.encode_decision(60 + usize::from(state.prev_qp_delta_nz), 0);
    }
    state.prev_qp_delta_nz = false;
    for (blk8, luma_blk) in i8x8.luma_q.iter().enumerate() {
        if (cbp_luma & (1 << blk8)) != 0 {
            let mut scan8 = [0i32; 64];
            for (k, slot) in scan8.iter_mut().enumerate() {
                *slot = luma_blk[usize::from(ZIGZAG_8X8[k])];
            }
            let (bx, by) = (mb_x * 4 + (blk8 & 1) * 2, mb_y * 4 + (blk8 >> 1) * 2);
            encode_cabac_block(cabac, state, BlockCat::Luma8x8, bx, by, false, true, &scan8);
        }
    }
    recon_intra_8x8_mb(
        recon,
        state,
        mb_x,
        mb_y,
        i8x8,
        &i16x16.pred_u,
        &i16x16.pred_v,
        i16x16.chroma_mode,
        cbp_chroma,
    );
    encode_and_recon_chroma_cabac(cabac, recon, state, mb_x, mb_y, qp_c, true, &i16x16.chroma);
}
fn encode_i4x4_mb_cabac(
    cabac: &mut CabacEncoder,
    recon: &mut FrameBuf,
    state: &mut EncState,
    mb_x: usize,
    mb_y: usize,
    qp_c: u8,
    pps: &Pps,
    slice_kind: CabacSliceKind,
    i4x4: &Intra4x4Prep,
    i16x16: &Intra16x16Prep,
) {
    let mb_addr = mb_y * state.mb_w + mb_x;
    let cbp_luma = i4x4.cbp_luma;
    let cbp_chroma = i16x16.chroma.4;
    state.mb_is_intra[mb_addr] = true;
    state.mb_is_i_nxn[mb_addr] = true;
    state.mb_skip[mb_addr] = false;
    state.mb_is_direct[mb_addr] = false;
    state.cbf_luma_dc[mb_addr] = false;
    encode_i_nxn_mb_type_cabac(cabac, state, mb_x, mb_y, mb_addr, slice_kind);
    if pps.transform_8x8_mode_flag {
        encode_use_8x8_cabac(cabac, state, mb_x, mb_y, false);
    }
    for (blk_idx, &(ox, oy)) in BLOCK_4X4_XY.iter().enumerate() {
        let mpm = intra_4x4_mpm(state, &i4x4.modes, mb_x, mb_y, ox, oy);
        encode_intra_nxn_mode_cabac(cabac, i4x4.modes[blk_idx], mpm);
    }
    encode_intra_chroma_pred_mode_cabac(cabac, state, mb_x, mb_y, i16x16.chroma_mode as u8);
    encode_cbp_cabac(cabac, state, mb_x, mb_y, cbp_luma, cbp_chroma);
    if cbp_luma != 0 || cbp_chroma != 0 {
        cabac.encode_decision(60 + usize::from(state.prev_qp_delta_nz), 0);
    }
    state.prev_qp_delta_nz = false;
    let tc_luma =
        encode_luma_4x4_blocks_cabac(cabac, state, mb_x, mb_y, cbp_luma, true, &i4x4.luma_q);
    recon_intra_4x4_mb(
        recon,
        state,
        mb_x,
        mb_y,
        i4x4,
        &i16x16.pred_u,
        &i16x16.pred_v,
        i16x16.chroma_mode,
        cbp_chroma,
        &tc_luma,
    );
    encode_and_recon_chroma_cabac(cabac, recon, state, mb_x, mb_y, qp_c, true, &i16x16.chroma);
}
fn encode_i16x16_mb_cabac(
    cabac: &mut CabacEncoder,
    recon: &mut FrameBuf,
    state: &mut EncState,
    mb_x: usize,
    mb_y: usize,
    qp: u8,
    qp_c: u8,
    slice_kind: CabacSliceKind,
    prep: &Intra16x16Prep,
) {
    let mb_addr = mb_y * state.mb_w + mb_x;
    let cbp_chroma = prep.chroma.4;
    let cbp_luma = if prep.has_luma_ac { 15u8 } else { 0u8 };
    state.mb_is_intra[mb_addr] = true;
    state.mb_is_i_nxn[mb_addr] = false;
    state.mb_transform_8x8[mb_addr] = false;
    state.mb_skip[mb_addr] = false;
    state.mb_is_direct[mb_addr] = false;
    state.mb_cbp[mb_addr] = (cbp_chroma << 4) | cbp_luma;
    encode_i16x16_mb_type_cabac(
        cabac,
        state,
        mb_x,
        mb_y,
        mb_addr,
        slice_kind,
        prep.has_luma_ac,
        cbp_chroma,
        prep.pred_mode as u8,
    );
    encode_intra_chroma_pred_mode_cabac(cabac, state, mb_x, mb_y, prep.chroma_mode as u8);
    cabac.encode_decision(60 + usize::from(state.prev_qp_delta_nz), 0);
    state.prev_qp_delta_nz = false;
    let dc_scan = zigzag_scan::<16>(&prep.dc_q, 0);
    state.cbf_luma_dc[mb_addr] = encode_cabac_block(
        cabac,
        state,
        BlockCat::LumaDc16x16,
        mb_x * 4,
        mb_y * 4,
        false,
        true,
        &dc_scan,
    );
    let mut tc_ac = [0u8; 16];
    for (blk_idx, &(ox, oy)) in BLOCK_4X4_XY.iter().enumerate() {
        let bx = mb_x * 4 + usize::from(ox / 4);
        let by = mb_y * 4 + usize::from(oy / 4);
        let idx = state.b4_idx(bx, by);
        if prep.has_luma_ac {
            let (ac_scan, tc) = zigzag_scan_nz::<15>(&prep.ac_q[blk_idx], 1);
            state.cbf_luma_ac[idx] = encode_cabac_block(
                cabac,
                state,
                BlockCat::LumaAc16x16,
                bx,
                by,
                false,
                true,
                &ac_scan,
            );
            tc_ac[blk_idx] = tc;
        } else {
            state.cbf_luma_ac[idx] = false;
        }
    }
    recon_intra_16x16_luma(recon, state, mb_x, mb_y, qp, prep, &tc_ac);
    encode_and_recon_chroma_cabac(cabac, recon, state, mb_x, mb_y, qp_c, true, &prep.chroma);
}
