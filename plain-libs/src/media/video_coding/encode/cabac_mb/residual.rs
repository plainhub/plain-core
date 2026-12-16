// Adapted from h264r-encoder 0.2.0 for in-process video conversion (see SOURCE.json).
use crate::media::video_coding::avc::frame::FrameBuf;
use crate::media::video_coding::avc::tables::cabac::{LAST_8X8_CTX, SIG_8X8_CTX};
use crate::media::video_coding::avc::tables::scan::BLOCK_4X4_XY;
use crate::media::video_coding::encode::cabac_write::CabacEncoder;
use crate::media::video_coding::encode::encoder::EncState;
use crate::media::video_coding::encode::mb::{ChromaQuant, recon_chroma_blocks, zigzag_scan};
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum BlockCat {
    LumaDc16x16 = 0,
    LumaAc16x16 = 1,
    Luma4x4 = 2,
    ChromaDc = 3,
    ChromaAc = 4,
    Luma8x8 = 5,
}
pub(crate) fn encode_use_8x8_cabac(
    cabac: &mut CabacEncoder,
    state: &mut EncState,
    mb_x: usize,
    mb_y: usize,
    use_8x8: bool,
) {
    let mb_addr = mb_y * state.mb_w + mb_x;
    let ca = usize::from(mb_x > 0 && state.mb_transform_8x8[mb_addr - 1]);
    let cb = usize::from(mb_y > 0 && state.mb_transform_8x8[mb_addr - state.mb_w]);
    cabac.encode_decision(399 + ca + cb, u8::from(use_8x8));
    state.mb_transform_8x8[mb_addr] = use_8x8;
}
pub(crate) fn encode_cbp_cabac(
    cabac: &mut CabacEncoder,
    state: &mut EncState,
    mb_x: usize,
    mb_y: usize,
    cbp_luma: u8,
    cbp_chroma: u8,
) {
    let mb_addr = mb_y * state.mb_w + mb_x;
    for blk8 in 0..4usize {
        let cond_a = if (blk8 & 1) == 1 {
            usize::from((cbp_luma & (1 << (blk8 - 1))) == 0)
        } else if mb_x == 0 {
            0
        } else if state.mb_skip[mb_addr - 1] {
            1
        } else {
            usize::from((state.mb_cbp[mb_addr - 1] & (1 << (blk8 + 1))) == 0)
        };
        let cond_b = if blk8 >= 2 {
            usize::from((cbp_luma & (1 << (blk8 - 2))) == 0)
        } else if mb_y == 0 {
            0
        } else if state.mb_skip[mb_addr - state.mb_w] {
            1
        } else {
            usize::from((state.mb_cbp[mb_addr - state.mb_w] & (1 << (blk8 + 2))) == 0)
        };
        cabac.encode_decision(73 + cond_a + 2 * cond_b, (cbp_luma >> blk8) & 1);
    }
    let c0_a = usize::from(
        mb_x > 0 && !state.mb_skip[mb_addr - 1] && (state.mb_cbp[mb_addr - 1] >> 4) != 0,
    );
    let c0_b = usize::from(
        mb_y > 0
            && !state.mb_skip[mb_addr - state.mb_w]
            && (state.mb_cbp[mb_addr - state.mb_w] >> 4) != 0,
    );
    cabac.encode_decision(77 + c0_a + 2 * c0_b, u8::from(cbp_chroma > 0));
    if cbp_chroma > 0 {
        let c1_a = usize::from(
            mb_x > 0 && !state.mb_skip[mb_addr - 1] && (state.mb_cbp[mb_addr - 1] >> 4) == 2,
        );
        let c1_b = usize::from(
            mb_y > 0
                && !state.mb_skip[mb_addr - state.mb_w]
                && (state.mb_cbp[mb_addr - state.mb_w] >> 4) == 2,
        );
        cabac.encode_decision(81 + c1_a + 2 * c1_b, u8::from(cbp_chroma == 2));
    }
    state.mb_cbp[mb_addr] = (cbp_chroma << 4) | cbp_luma;
}
pub(crate) fn encode_luma_4x4_blocks_cabac(
    cabac: &mut CabacEncoder,
    state: &mut EncState,
    mb_x: usize,
    mb_y: usize,
    cbp_luma: u8,
    is_intra_cur: bool,
    luma_q: &[[i32; 16]; 16],
) -> [u8; 16] {
    let mut tc_luma = [0u8; 16];
    for (blk_idx, &(ox, oy)) in BLOCK_4X4_XY.iter().enumerate() {
        let bx = mb_x * 4 + usize::from(ox / 4);
        let by = mb_y * 4 + usize::from(oy / 4);
        let idx = state.b4_idx(bx, by);
        if (cbp_luma & (1 << (blk_idx / 4))) != 0 {
            let (scan, tc) = zigzag_scan_nz::<16>(&luma_q[blk_idx], 0);
            state.cbf_luma_ac[idx] = encode_cabac_block(
                cabac,
                state,
                BlockCat::Luma4x4,
                bx,
                by,
                false,
                is_intra_cur,
                &scan,
            );
            tc_luma[blk_idx] = tc;
        } else {
            state.cbf_luma_ac[idx] = false;
        }
    }
    tc_luma
}
pub(crate) fn encode_and_recon_chroma_cabac(
    cabac: &mut CabacEncoder,
    recon: &mut FrameBuf,
    state: &mut EncState,
    mb_x: usize,
    mb_y: usize,
    qp_c: u8,
    is_intra: bool,
    chroma: &ChromaQuant,
) {
    let (u_dc_q, u_ac_q, v_dc_q, v_ac_q, cbp_chroma) = chroma;
    let mb_addr = mb_y * state.mb_w + mb_x;
    let mut tc_u = [0u8; 4];
    let mut tc_v = [0u8; 4];
    if *cbp_chroma == 0 {
        state.cbf_cb_dc[mb_addr] = false;
        state.cbf_cr_dc[mb_addr] = false;
        for blk in 0..4usize {
            let bc = state.bc_idx(mb_x * 2 + (blk & 1), mb_y * 2 + (blk >> 1));
            state.cbf_cb_ac[bc] = false;
            state.cbf_cr_ac[bc] = false;
        }
    } else {
        state.cbf_cb_dc[mb_addr] = encode_cabac_block(
            cabac,
            state,
            BlockCat::ChromaDc,
            mb_x * 2,
            mb_y * 2,
            false,
            is_intra,
            u_dc_q,
        );
        state.cbf_cr_dc[mb_addr] = encode_cabac_block(
            cabac,
            state,
            BlockCat::ChromaDc,
            mb_x * 2,
            mb_y * 2,
            true,
            is_intra,
            v_dc_q,
        );
        for is_cr in [false, true] {
            let ac_q = if is_cr { v_ac_q } else { u_ac_q };
            let tc_arr = if is_cr { &mut tc_v } else { &mut tc_u };
            for (blk, ac_block) in ac_q.iter().enumerate() {
                let bx = mb_x * 2 + (blk & 1);
                let by = mb_y * 2 + (blk >> 1);
                let bc = state.bc_idx(bx, by);
                let cbf = if *cbp_chroma == 2 {
                    let (ac_scan, tc) = zigzag_scan_nz::<15>(ac_block, 1);
                    tc_arr[blk] = tc;
                    encode_cabac_block(
                        cabac,
                        state,
                        BlockCat::ChromaAc,
                        bx,
                        by,
                        is_cr,
                        is_intra,
                        &ac_scan,
                    )
                } else {
                    false
                };
                if is_cr {
                    state.cbf_cr_ac[bc] = cbf;
                } else {
                    state.cbf_cb_ac[bc] = cbf;
                }
            }
        }
    }
    recon_chroma_blocks(recon, state, mb_x, mb_y, qp_c, chroma, &tc_u, &tc_v);
}
fn cbf_ctx_inc(
    state: &EncState,
    cat: BlockCat,
    bx: usize,
    by: usize,
    is_cr: bool,
    is_intra_cur: bool,
) -> usize {
    let mb_x = match cat {
        BlockCat::ChromaDc | BlockCat::ChromaAc => bx / 2,
        _ => bx / 4,
    };
    let mb_y = match cat {
        BlockCat::ChromaDc | BlockCat::ChromaAc => by / 2,
        _ => by / 4,
    };
    let mb_addr = mb_y * state.mb_w + mb_x;
    match cat {
        BlockCat::LumaDc16x16 => {
            let ca = if mb_x == 0 {
                usize::from(is_intra_cur)
            } else {
                let a = mb_addr - 1;
                usize::from(
                    !state.mb_skip[a]
                        && state.mb_is_intra[a]
                        && !state.mb_is_i_nxn[a]
                        && state.cbf_luma_dc[a],
                )
            };
            let cb = if mb_y == 0 {
                usize::from(is_intra_cur)
            } else {
                let b = mb_addr - state.mb_w;
                usize::from(
                    !state.mb_skip[b]
                        && state.mb_is_intra[b]
                        && !state.mb_is_i_nxn[b]
                        && state.cbf_luma_dc[b],
                )
            };
            ca + 2 * cb
        }
        BlockCat::ChromaDc => {
            let arr = if is_cr {
                &state.cbf_cr_dc
            } else {
                &state.cbf_cb_dc
            };
            let ca = if mb_x == 0 {
                usize::from(is_intra_cur)
            } else {
                usize::from(!state.mb_skip[mb_addr - 1] && arr[mb_addr - 1])
            };
            let cb = if mb_y == 0 {
                usize::from(is_intra_cur)
            } else {
                usize::from(!state.mb_skip[mb_addr - state.mb_w] && arr[mb_addr - state.mb_w])
            };
            ca + 2 * cb
        }
        BlockCat::LumaAc16x16 | BlockCat::Luma4x4 => {
            let ca = if bx == 0 {
                usize::from(is_intra_cur)
            } else if (bx & 3) == 0 && state.mb_skip[mb_addr - 1] {
                0
            } else {
                usize::from(state.cbf_luma_ac[state.b4_idx(bx - 1, by)])
            };
            let cb = if by == 0 {
                usize::from(is_intra_cur)
            } else if (by & 3) == 0 && state.mb_skip[mb_addr - state.mb_w] {
                0
            } else {
                usize::from(state.cbf_luma_ac[state.b4_idx(bx, by - 1)])
            };
            ca + 2 * cb
        }
        BlockCat::ChromaAc => {
            let arr = if is_cr {
                &state.cbf_cr_ac
            } else {
                &state.cbf_cb_ac
            };
            let ca = if bx == 0 {
                usize::from(is_intra_cur)
            } else if (bx & 1) == 0 && state.mb_skip[mb_addr - 1] {
                0
            } else {
                usize::from(arr[state.bc_idx(bx - 1, by)])
            };
            let cb = if by == 0 {
                usize::from(is_intra_cur)
            } else if (by & 1) == 0 && state.mb_skip[mb_addr - state.mb_w] {
                0
            } else {
                usize::from(arr[state.bc_idx(bx, by - 1)])
            };
            ca + 2 * cb
        }
        BlockCat::Luma8x8 => 0,
    }
}
pub(super) fn zigzag_scan_nz<const N: usize>(coeffs: &[i32; 16], offset: usize) -> ([i32; N], u8) {
    let scan = zigzag_scan::<N>(coeffs, offset);
    let tc = scan.iter().filter(|&&v| v != 0).count() as u8;
    (scan, tc)
}
pub(super) fn encode_cabac_block(
    cabac: &mut CabacEncoder,
    state: &EncState,
    cat: BlockCat,
    bx: usize,
    by: usize,
    is_cr: bool,
    is_intra_cur: bool,
    coeffs: &[i32],
) -> bool {
    let Some(last_nz) = coeffs.iter().rposition(|&c| c != 0) else {
        if cat != BlockCat::Luma8x8 {
            let inc = cbf_ctx_inc(state, cat, bx, by, is_cr, is_intra_cur);
            cabac.encode_decision(85 + (cat as usize) * 4 + inc, 0);
        }
        return false;
    };
    if cat != BlockCat::Luma8x8 {
        let inc = cbf_ctx_inc(state, cat, bx, by, is_cr, is_intra_cur);
        cabac.encode_decision(85 + (cat as usize) * 4 + inc, 1);
    }
    let (sig_base, last_base, level_base) = match cat {
        BlockCat::LumaDc16x16 => (105usize, 166usize, 227usize),
        BlockCat::LumaAc16x16 => (120, 181, 237),
        BlockCat::Luma4x4 => (134, 195, 247),
        BlockCat::ChromaDc => (149, 210, 257),
        BlockCat::ChromaAc => (152, 213, 266),
        BlockCat::Luma8x8 => (402, 417, 426),
    };
    let is_8x8 = cat == BlockCat::Luma8x8;
    for (i, &c) in coeffs
        .iter()
        .take(coeffs.len().saturating_sub(1))
        .enumerate()
    {
        let sig = u8::from(c != 0);
        let sig_ctx = sig_base + if is_8x8 { SIG_8X8_CTX[i] } else { i };
        cabac.encode_decision(sig_ctx, sig);
        if sig != 0 {
            let is_last = u8::from(i == last_nz);
            let last_ctx = last_base + if is_8x8 { LAST_8X8_CTX[i] } else { i };
            cabac.encode_decision(last_ctx, is_last);
            if is_last != 0 {
                break;
            }
        }
    }
    let mut num_eq1 = 0u32;
    let mut num_gt1 = 0u32;
    let max_gt1_ctx = if cat == BlockCat::ChromaDc {
        3u32
    } else {
        4u32
    };
    for &c in coeffs[..=last_nz].iter().rev() {
        if c == 0 {
            continue;
        }
        let abs_m1 = c.unsigned_abs() - 1;
        let ctx_bin0 = level_base
            + if num_gt1 != 0 {
                0
            } else {
                (1 + num_eq1).min(4) as usize
            };
        let ctx_gt0 = level_base + 5 + num_gt1.min(max_gt1_ctx) as usize;
        cabac.encode_ueg3(abs_m1, ctx_bin0, ctx_gt0);
        cabac.encode_bypass(u8::from(c < 0));
        if abs_m1 == 0 {
            num_eq1 += 1;
        } else {
            num_gt1 += 1;
        }
    }
    true
}
