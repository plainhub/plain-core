// Adapted from h264r-encoder 0.2.0 for in-process video conversion (see SOURCE.json).
mod intra;
mod residual;
use crate::media::video_coding::avc::bits::BitWriter;
use crate::media::video_coding::avc::frame::FrameBuf;
use crate::media::video_coding::avc::nal::{NalHeader, NalUnit, NalUnitType};
use crate::media::video_coding::avc::params::{Pps, Sps};
use crate::media::video_coding::avc::tables::scan::chroma_qp;
use crate::media::video_coding::encode::cabac_write::CabacEncoder;

use crate::media::video_coding::encode::cost::{lambda_motion, satd_16x16};
use crate::media::video_coding::encode::encoder::{
    EncState, compute_deterministic_mvs, write_i_slice_header, write_p_slice_header,
};
use crate::media::video_coding::encode::mb::{
    InterPPrep, deblock_recon, prepare_p_mb, recon_p_16x16_luma, recon_p_skip_mb,
};
use crate::media::video_coding::encode::me::mv_cost;
pub(crate) use intra::{IntraCandidates, encode_best_intra_mb_cabac};
pub(crate) use residual::{
    encode_and_recon_chroma_cabac, encode_cbp_cabac, encode_luma_4x4_blocks_cabac,
    encode_use_8x8_cabac,
};
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum CabacSliceKind {
    I,
    P,
}
pub(crate) fn encode_i_slice_cabac(
    src: &FrameBuf,
    recon: &mut FrameBuf,
    sps: &Sps,
    pps: &Pps,
    idr_pic_id: u32,
    qp: u8,
) -> Vec<u8> {
    let mb_w = sps.width_in_mbs as usize;
    let mb_h = sps.height_in_mbs as usize;
    let total_mbs = mb_w * mb_h;
    let mut state = EncState::new(mb_w, mb_h);
    let mut w = BitWriter::with_capacity(total_mbs * 32);
    write_i_slice_header(&mut w, sps, pps, idr_pic_id, qp);
    w.align_to_byte_ones();
    let mut cabac = CabacEncoder::new(2, 0, qp);
    let qp_c = chroma_qp(qp, 0);
    for mb_y in 0..mb_h {
        for mb_x in 0..mb_w {
            let mb_idx = mb_y * mb_w + mb_x;
            let cand = IntraCandidates::prepare(
                src,
                recon,
                &state,
                pps,
                mb_x,
                mb_y,
                qp,
                qp_c,
                CabacSliceKind::I,
            );
            encode_best_intra_mb_cabac(
                &mut cabac,
                recon,
                &mut state,
                mb_x,
                mb_y,
                qp,
                qp_c,
                pps,
                CabacSliceKind::I,
                &cand,
            );
            cabac.encode_terminate(u8::from(mb_idx + 1 == total_mbs));
        }
    }
    w.write_bytes(&cabac.into_bytes());
    deblock_recon(recon, &state, pps, qp);
    NalUnit {
        header: NalHeader {
            nal_ref_idc: 3,
            nal_unit_type: NalUnitType::SliceIdr,
        },
        rbsp: w.into_bytes(),
    }
    .to_raw_bytes()
}
pub(crate) fn encode_p_slice_cabac(
    src: &FrameBuf,
    ref_pic: &FrameBuf,
    recon: &mut FrameBuf,
    sps: &Sps,
    pps: &Pps,
    frame_num: u32,
    poc_lsb: u32,
    qp: u8,
) -> Vec<u8> {
    let mb_w = sps.width_in_mbs as usize;
    let mb_h = sps.height_in_mbs as usize;
    let total_mbs = mb_w * mb_h;
    let mut state = EncState::new(mb_w, mb_h);
    let pre_mvs = compute_deterministic_mvs(src, ref_pic, mb_w, mb_h, qp);
    let mut w = BitWriter::with_capacity(total_mbs * 24);
    write_p_slice_header(&mut w, sps, pps, frame_num, poc_lsb, qp);
    w.align_to_byte_ones();
    let mut cabac = CabacEncoder::new(0, 0, qp);
    let qp_c = chroma_qp(qp, 0);
    let lambda = lambda_motion(qp);
    let src_stride = src.y_stride();
    for mb_y in 0..mb_h {
        for mb_x in 0..mb_w {
            let mb_idx = mb_y * mb_w + mb_x;
            let src_off = mb_y * 16 * src_stride + mb_x * 16;
            let prep = prepare_p_mb(src, ref_pic, &state, mb_x, mb_y, pre_mvs[mb_idx], qp, qp_c);
            let pred_satd = satd_16x16(&src.y[src_off..], src_stride, &prep.pred_y, 16);
            let p_cost = pred_satd
                .saturating_add(mv_cost(prep.mv, prep.mvp, lambda))
                .saturating_add(lambda.saturating_mul(3));
            let intra = IntraCandidates::prepare(
                src,
                recon,
                &state,
                pps,
                mb_x,
                mb_y,
                qp,
                qp_c,
                CabacSliceKind::P,
            );
            let best_intra_cost = intra.best_cost();
            if prep.cbp_luma == 0
                && prep.chroma.4 == 0
                && prep.mv == prep.skip_mv
                && pred_satd <= best_intra_cost
            {
                encode_mb_skip_flag_p(&mut cabac, &state, mb_x, mb_y, true);
                recon_p_skip_mb(recon, &mut state, mb_x, mb_y, &prep);
            } else {
                encode_mb_skip_flag_p(&mut cabac, &state, mb_x, mb_y, false);
                if best_intra_cost < p_cost {
                    encode_best_intra_mb_cabac(
                        &mut cabac,
                        recon,
                        &mut state,
                        mb_x,
                        mb_y,
                        qp,
                        qp_c,
                        pps,
                        CabacSliceKind::P,
                        &intra,
                    );
                } else {
                    encode_p16x16_mb_cabac(
                        &mut cabac, recon, &mut state, mb_x, mb_y, qp, qp_c, pps, &prep,
                    );
                }
            }
            cabac.encode_terminate(u8::from(mb_idx + 1 == total_mbs));
        }
    }
    w.write_bytes(&cabac.into_bytes());
    deblock_recon(recon, &state, pps, qp);
    let nal = NalUnit {
        header: NalHeader {
            nal_ref_idc: 2,
            nal_unit_type: NalUnitType::SliceNonIdr,
        },
        rbsp: w.into_bytes(),
    }
    .to_raw_bytes();
    nal
}
fn encode_mb_skip_flag_p(
    cabac: &mut CabacEncoder,
    state: &EncState,
    mb_x: usize,
    mb_y: usize,
    skip: bool,
) {
    let mb_addr = mb_y * state.mb_w + mb_x;
    let ca = usize::from(mb_x > 0 && !state.mb_skip[mb_addr - 1]);
    let cb = usize::from(mb_y > 0 && !state.mb_skip[mb_addr - state.mb_w]);
    cabac.encode_decision(11 + ca + cb, u8::from(skip));
}
fn encode_p16x16_mb_cabac(
    cabac: &mut CabacEncoder,
    recon: &mut FrameBuf,
    state: &mut EncState,
    mb_x: usize,
    mb_y: usize,
    qp: u8,
    qp_c: u8,
    pps: &Pps,
    prep: &InterPPrep,
) {
    let mb_addr = mb_y * state.mb_w + mb_x;
    let cbp_luma = prep.cbp_luma;
    let cbp_chroma = prep.chroma.4;
    state.mb_is_intra[mb_addr] = false;
    state.mb_is_i_nxn[mb_addr] = false;
    state.mb_transform_8x8[mb_addr] = false;
    state.mb_skip[mb_addr] = false;
    state.cbf_luma_dc[mb_addr] = false;
    cabac.encode_decision(14, 0);
    cabac.encode_decision(15, 0);
    cabac.encode_decision(16, 0);
    let mvd = [
        prep.mv[0].wrapping_sub(prep.mvp[0]),
        prep.mv[1].wrapping_sub(prep.mvp[1]),
    ];
    encode_mvd_comp_cabac(cabac, &mut state.mvd_l0, state.mb_w, mb_x, mb_y, mvd);
    encode_cbp_cabac(cabac, state, mb_x, mb_y, cbp_luma, cbp_chroma);
    if pps.transform_8x8_mode_flag && cbp_luma != 0 {
        encode_use_8x8_cabac(cabac, state, mb_x, mb_y, false);
    }
    if cbp_luma != 0 || cbp_chroma != 0 {
        cabac.encode_decision(60 + usize::from(state.prev_qp_delta_nz), 0);
    }
    state.prev_qp_delta_nz = false;
    let tc_luma =
        encode_luma_4x4_blocks_cabac(cabac, state, mb_x, mb_y, cbp_luma, false, &prep.luma_q);
    recon_p_16x16_luma(recon, state, mb_x, mb_y, qp, prep, &tc_luma);
    encode_and_recon_chroma_cabac(cabac, recon, state, mb_x, mb_y, qp_c, false, &prep.chroma);
}
pub(crate) fn encode_mvd_comp_cabac(
    cabac: &mut CabacEncoder,
    mvd_list: &mut [[i16; 2]],
    mb_w: usize,
    mb_x: usize,
    mb_y: usize,
    mvd: [i16; 2],
) {
    let bx0 = mb_x * 4;
    let by0 = mb_y * 4;
    let stride = mb_w * 4;
    let mvd_a = if bx0 > 0 {
        mvd_list[by0 * stride + bx0 - 1]
    } else {
        [0, 0]
    };
    let mvd_b = if by0 > 0 {
        mvd_list[(by0 - 1) * stride + bx0]
    } else {
        [0, 0]
    };
    for (comp, base) in [(0usize, 40usize), (1usize, 47usize)] {
        let abs_sum = u32::from(mvd_a[comp].unsigned_abs()) + u32::from(mvd_b[comp].unsigned_abs());
        let inc0 = if abs_sum < 3 {
            0
        } else if abs_sum <= 32 {
            1
        } else {
            2
        };
        cabac.encode_ueg0(i32::from(mvd[comp]), base, inc0);
    }
    for dy in 0..4 {
        for dx in 0..4 {
            mvd_list[(by0 + dy) * stride + bx0 + dx] = mvd;
        }
    }
}
