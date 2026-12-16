// Adapted from amr-nb 0.2.4 for decoding (see SOURCE.json).
use crate::media::video_coding::amr_nb::basic_op::{
    Flag, add, l_add, l_extract, l_mac, l_msu, l_mult, l_shl, l_shr, l_shr_r, l_sub, mpy_32_16,
    mult, neg_shr, negate, round, shl, sub,
};
pub(crate) use crate::media::video_coding::amr_nb::cnst::{CodecMode, M, MP1};
use crate::media::video_coding::amr_nb::tables::{
    DICO1_LSF_3, DICO1_LSF_5, DICO2_LSF_3, DICO2_LSF_5, DICO3_LSF_3, DICO3_LSF_5, DICO4_LSF_5,
    DICO5_LSF_5, MEAN_LSF_3, MEAN_LSF_5, MR515_3_LSF, MR795_1_LSF, PAST_RQ_INIT, PRED_FAC_3, SLOPE,
    TABLE,
};
const LSF_GAP: i16 = 205;
const LSP_PRED_FAC_MR122: i16 = 21299;
const EXPCONST: i16 = 5243;
const DICO1_SIZE: i16 = 256;
const DICO2_SIZE: i16 = 512;
const DICO3_SIZE: i16 = 512;
const MR515_3_SIZE: i16 = 128;
const MR795_1_SIZE: i16 = 512;
pub(crate) fn lsf_lsp(lsf: &[i16], lsp: &mut [i16], m: usize, ov: &mut Flag) {
    for i in 0..m {
        let ind = (lsf[i] >> 8) as usize;
        let offset = lsf[i] & 0x00ff;
        let l_tmp = l_mult(sub(TABLE[ind + 1], TABLE[ind], ov), offset, ov);
        lsp[i] = add(TABLE[ind], l_shr(l_tmp, 9, ov) as i16, ov);
    }
}
pub(crate) fn lsp_lsf(lsp: &[i16], lsf: &mut [i16], m: usize, ov: &mut Flag) {
    let mut ind: usize = 63;
    for i in (0..m).rev() {
        while sub(TABLE[ind], lsp[i], ov) < 0 {
            ind -= 1;
        }
        let l_tmp = l_mult(sub(lsp[i], TABLE[ind], ov), SLOPE[ind], ov);
        let v = round(l_shl(l_tmp, 3, ov), ov);
        lsf[i] = add(v, shl((ind) as i16, 8, ov), ov);
    }
}
pub(crate) fn reorder_lsf(lsf: &mut [i16], min_dist: i16, n: usize, ov: &mut Flag) {
    let mut lsf_min = min_dist;
    for v in lsf.iter_mut().take(n) {
        if sub(*v, lsf_min, ov) < 0 {
            *v = lsf_min;
        }
        lsf_min = add(*v, min_dist, ov);
    }
}
fn get_lsp_pol(lsp: &[i16], f: &mut [i32; 6], ov: &mut Flag) {
    if !get_lsp_pol_fast(lsp, f) {
        get_lsp_pol_exact(lsp, f, ov);
    }
}
fn get_lsp_pol_fast(lsp: &[i16], f: &mut [i32; 6]) -> bool {
    let mut g = [0i64; 6];
    g[0] = 1 << 24;
    g[1] = -((lsp[0] as i64) << 10);
    let mut acc = 0i64;
    let (mut l, mut fi) = (2usize, 2usize);
    for i in 2..=5usize {
        g[fi] = g[fi - 2];
        for _ in 1..i {
            let t0 = (((g[fi - 1] >> 1) * lsp[l] as i64) >> 15) << 2;
            let a = g[fi] + g[fi - 2];
            let v = a - t0;
            acc |= (t0 ^ (t0 >> 63)) | (a ^ (a >> 63)) | (v ^ (v >> 63));
            g[fi] = v;
            fi -= 1;
        }
        g[fi] -= (lsp[l] as i64) << 10;
        acc |= g[fi] ^ (g[fi] >> 63);
        fi += i;
        l += 2;
    }
    *f = g.map(|v| v as i32);
    acc < 1 << 30
}
#[cold]
fn get_lsp_pol_exact(lsp: &[i16], f: &mut [i32; 6], ov: &mut Flag) {
    let mut l = 0usize;
    f[0] = l_mult(4096, 2048, ov);
    f[1] = l_msu(0, lsp[l], 512, ov);
    l += 2;
    let mut fi = 2usize;
    for i in 2..=5usize {
        f[fi] = f[fi - 2];
        for _ in 1..i {
            let (hi, lo) = l_extract(f[fi - 1], ov);
            let t0 = l_shl(mpy_32_16(hi, lo, lsp[l], ov), 1, ov);
            f[fi] = l_add(f[fi], f[fi - 2], ov);
            f[fi] = l_sub(f[fi], t0, ov);
            fi -= 1;
        }
        f[fi] = l_msu(f[fi], lsp[l], 512, ov);
        fi += i;
        l += 2;
    }
}
pub(crate) fn lsp_az(lsp: &[i16], a: &mut [i16], ov: &mut Flag) {
    let mut f1 = [0i32; 6];
    let mut f2 = [0i32; 6];
    get_lsp_pol(&lsp[0..], &mut f1, ov);
    get_lsp_pol(&lsp[1..], &mut f2, ov);
    for i in (1..=5usize).rev() {
        f1[i] = l_add(f1[i], f1[i - 1], ov);
        f2[i] = l_sub(f2[i], f2[i - 1], ov);
    }
    a[0] = 4096;
    let mut j = 10usize;
    for i in 1..=5usize {
        a[i] = l_shr_r(l_add(f1[i], f2[i], ov), 13, ov) as i16;
        a[j] = l_shr_r(l_sub(f1[i], f2[i], ov), 13, ov) as i16;
        j -= 1;
    }
}
fn half_sum(a: &[i16], b: &[i16], out: &mut [i16; M]) {
    for i in 0..M {
        out[i] = (a[i] >> 1).wrapping_add(b[i] >> 1);
    }
}
pub(crate) fn int_lpc_1and3(
    lsp_old: &[i16],
    lsp_mid: &[i16],
    lsp_new: &[i16],
    az: &mut [i16],
    ov: &mut Flag,
) {
    let mut lsp = [0i16; M];
    half_sum(lsp_old, lsp_mid, &mut lsp);
    lsp_az(&lsp, &mut az[0..], ov);
    lsp_az(lsp_mid, &mut az[MP1..], ov);
    half_sum(lsp_mid, lsp_new, &mut lsp);
    lsp_az(&lsp, &mut az[2 * MP1..], ov);
    lsp_az(lsp_new, &mut az[3 * MP1..], ov);
}
fn int_1to3_step(lsp_old: &[i16], lsp_new: &[i16], step: usize, lsp: &mut [i16; M]) {
    for i in 0..M {
        lsp[i] = match step {
            0 => {
                let temp = lsp_old[i].wrapping_sub(lsp_old[i] >> 2);
                temp.wrapping_add(lsp_new[i] >> 2)
            }
            1 => (lsp_new[i] >> 1).wrapping_add(lsp_old[i] >> 1),
            _ => {
                let temp = lsp_new[i].wrapping_sub(lsp_new[i] >> 2);
                temp.wrapping_add(lsp_old[i] >> 2)
            }
        };
    }
}
pub(crate) fn int_lpc_1to3(lsp_old: &[i16], lsp_new: &[i16], az: &mut [i16], ov: &mut Flag) {
    let mut lsp = [0i16; M];
    for step in 0..3 {
        int_1to3_step(lsp_old, lsp_new, step, &mut lsp);
        lsp_az(&lsp, &mut az[step * MP1..], ov);
    }
    lsp_az(lsp_new, &mut az[3 * MP1..], ov);
}
pub(crate) fn int_lsf(
    lsf_old: &[i16],
    lsf_new: &[i16],
    i_subfr: i16,
    lsf_out: &mut [i16],
    ov: &mut Flag,
) {
    match i_subfr {
        0 => {
            for i in (0..M).rev() {
                let temp1 = neg_shr(lsf_old[i] as i32, 2) as i16;
                let temp2 = neg_shr(lsf_new[i] as i32, 2) as i16;
                lsf_out[i] = add(lsf_old[i].wrapping_sub(temp1), temp2, ov);
            }
        }
        40 => {
            for i in (0..M).rev() {
                let temp1 = neg_shr(lsf_old[i] as i32, 1) as i16;
                let temp2 = neg_shr(lsf_new[i] as i32, 1) as i16;
                lsf_out[i] = temp1.wrapping_add(temp2);
            }
        }
        80 => {
            for i in (0..M).rev() {
                let temp1 = neg_shr(lsf_old[i] as i32, 2) as i16;
                let temp2 = neg_shr(lsf_new[i] as i32, 2) as i16;
                lsf_out[i] = add(temp1, lsf_new[i].wrapping_sub(temp2), ov);
            }
        }
        120 => {
            for i in (0..M).rev() {
                lsf_out[i] = lsf_new[i];
            }
        }
        _ => {}
    }
}
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct DPlsfState {
    pub past_r_q: [i16; M],
    pub past_lsf_q: [i16; M],
}
impl DPlsfState {
    pub(crate) fn reset(&mut self) {
        self.past_r_q = [0; M];
        self.past_lsf_q = MEAN_LSF_5;
    }
}
pub(crate) fn init_d_plsf_3(st: &mut DPlsfState, index: i16) {
    let o = index as usize * M;
    st.past_r_q.copy_from_slice(&PAST_RQ_INIT[o..o + M]);
}
pub(crate) fn d_plsf_3(
    st: &mut DPlsfState,
    mode: CodecMode,
    bfi: i16,
    indice: &[i16],
    lsp1_q: &mut [i16],
    ov: &mut Flag,
) {
    const ALPHA: i16 = 29491;
    const ONE_ALPHA: i16 = 3277;
    let mut lsf1_r = [0i16; M];
    let mut lsf1_q = [0i16; M];
    if bfi != 0 {
        for i in 0..M {
            let temp = mult(st.past_lsf_q[i], ALPHA, ov);
            let index = mult(MEAN_LSF_3[i], ONE_ALPHA, ov);
            lsf1_q[i] = add(index, temp, ov);
        }
        if mode != CodecMode::MRDTX {
            for i in 0..M {
                let mut temp = mult(st.past_r_q[i], PRED_FAC_3[i], ov);
                temp = add(MEAN_LSF_3[i], temp, ov);
                st.past_r_q[i] = sub(lsf1_q[i], temp, ov);
            }
        } else {
            for i in 0..M {
                let temp = add(MEAN_LSF_3[i], st.past_r_q[i], ov);
                st.past_r_q[i] = sub(lsf1_q[i], temp, ov);
            }
        }
    } else {
        let index_limit_2: i16 = (DICO2_SIZE - 1) * 3;
        let p_cb2: &[i16] = &DICO2_LSF_3;
        let (p_cb1, p_cb3, index_limit_1, index_limit_3): (&[i16], &[i16], i16, i16) =
            if mode == CodecMode::MR475 || mode == CodecMode::MR515 {
                (
                    &DICO1_LSF_3,
                    &MR515_3_LSF,
                    (DICO1_SIZE - 1) * 3,
                    (MR515_3_SIZE - 1) * 4,
                )
            } else if mode == CodecMode::MR795 {
                (
                    &MR795_1_LSF,
                    &DICO3_LSF_3,
                    (MR795_1_SIZE - 1) * 3,
                    (DICO3_SIZE - 1) * 4,
                )
            } else {
                (
                    &DICO1_LSF_3,
                    &DICO3_LSF_3,
                    (DICO1_SIZE - 1) * 3,
                    (DICO3_SIZE - 1) * 4,
                )
            };
        let mut index = indice[0];
        let mut temp = index.wrapping_add(index.wrapping_shl(1));
        if temp > index_limit_1 {
            temp = index_limit_1;
        }
        let p = temp as usize;
        lsf1_r[0..3].copy_from_slice(&p_cb1[p..p + 3]);
        index = indice[1];
        if mode == CodecMode::MR475 || mode == CodecMode::MR515 {
            index = index.wrapping_shl(1);
        }
        temp = index.wrapping_add(index.wrapping_shl(1));
        if temp > index_limit_2 {
            temp = index_limit_2;
        }
        let p = temp as usize;
        lsf1_r[3..6].copy_from_slice(&p_cb2[p..p + 3]);
        index = indice[2];
        temp = index.wrapping_shl(2);
        if temp > index_limit_3 {
            temp = index_limit_3;
        }
        let p = temp as usize;
        lsf1_r[6..10].copy_from_slice(&p_cb3[p..p + 4]);
        if mode != CodecMode::MRDTX {
            for i in 0..M {
                let mut temp = mult(st.past_r_q[i], PRED_FAC_3[i], ov);
                temp = add(MEAN_LSF_3[i], temp, ov);
                lsf1_q[i] = add(lsf1_r[i], temp, ov);
                st.past_r_q[i] = lsf1_r[i];
            }
        } else {
            for i in 0..M {
                let temp = add(MEAN_LSF_3[i], st.past_r_q[i], ov);
                lsf1_q[i] = add(lsf1_r[i], temp, ov);
                st.past_r_q[i] = lsf1_r[i];
            }
        }
    }
    reorder_lsf(&mut lsf1_q, LSF_GAP, M, ov);
    st.past_lsf_q = lsf1_q;
    lsf_lsp(&lsf1_q, lsp1_q, M, ov);
}
pub(crate) fn d_plsf_5(
    st: &mut DPlsfState,
    bfi: i16,
    indice: &[i16],
    lsp1_q: &mut [i16],
    lsp2_q: &mut [i16],
    ov: &mut Flag,
) {
    const ALPHA: i32 = 31128;
    const ONE_ALPHA: i32 = 1639;
    let mut lsf1_r = [0i16; M];
    let mut lsf2_r = [0i16; M];
    let mut lsf1_q = [0i16; M];
    let mut lsf2_q = [0i16; M];
    if bfi != 0 {
        for i in 0..M {
            let temp = ((st.past_lsf_q[i] as i32 * ALPHA) >> 15) as i16;
            let sign = ((MEAN_LSF_5[i] as i32 * ONE_ALPHA) >> 15) as i16;
            lsf1_q[i] = add(sign, temp, ov);
            lsf2_q[i] = lsf1_q[i];
            let temp = ((st.past_r_q[i] as i32 * LSP_PRED_FAC_MR122 as i32) >> 15) as i16;
            let temp = add(MEAN_LSF_5[i], temp, ov);
            st.past_r_q[i] = sub(lsf2_q[i], temp, ov);
        }
    } else {
        let p = shl(indice[0], 2, ov) as usize;
        let d = &DICO1_LSF_5[p..p + 4];
        (lsf1_r[0], lsf1_r[1], lsf2_r[0], lsf2_r[1]) = (d[0], d[1], d[2], d[3]);
        let p = shl(indice[1], 2, ov) as usize;
        let d = &DICO2_LSF_5[p..p + 4];
        (lsf1_r[2], lsf1_r[3], lsf2_r[2], lsf2_r[3]) = (d[0], d[1], d[2], d[3]);
        let sign = indice[2] & 1;
        let i = neg_shr(indice[2] as i32, 1) as i16;
        let p = shl(i, 2, ov) as usize;
        let d = &DICO3_LSF_5[p..p + 4];
        if sign == 0 {
            (lsf1_r[4], lsf1_r[5], lsf2_r[4], lsf2_r[5]) = (d[0], d[1], d[2], d[3]);
        } else {
            lsf1_r[4] = negate(d[0]);
            lsf1_r[5] = negate(d[1]);
            lsf2_r[4] = negate(d[2]);
            lsf2_r[5] = negate(d[3]);
        }
        let p = shl(indice[3], 2, ov) as usize;
        let d = &DICO4_LSF_5[p..p + 4];
        (lsf1_r[6], lsf1_r[7], lsf2_r[6], lsf2_r[7]) = (d[0], d[1], d[2], d[3]);
        let p = shl(indice[4], 2, ov) as usize;
        let d = &DICO5_LSF_5[p..p + 4];
        (lsf1_r[8], lsf1_r[9], lsf2_r[8], lsf2_r[9]) = (d[0], d[1], d[2], d[3]);
        for i in 0..M {
            let mut temp = mult(st.past_r_q[i], LSP_PRED_FAC_MR122, ov);
            temp = add(MEAN_LSF_5[i], temp, ov);
            lsf1_q[i] = add(lsf1_r[i], temp, ov);
            lsf2_q[i] = add(lsf2_r[i], temp, ov);
            st.past_r_q[i] = lsf2_r[i];
        }
    }
    reorder_lsf(&mut lsf1_q, LSF_GAP, M, ov);
    reorder_lsf(&mut lsf2_q, LSF_GAP, M, ov);
    st.past_lsf_q = lsf2_q;
    lsf_lsp(&lsf1_q, lsp1_q, M, ov);
    lsf_lsp(&lsf2_q, lsp2_q, M, ov);
}
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct LspAvgState {
    pub lsp_mean_save: [i16; M],
}
impl LspAvgState {
    pub(crate) fn reset(&mut self) {
        self.lsp_mean_save = MEAN_LSF_5;
    }
}
pub(crate) fn lsp_avg(st: &mut LspAvgState, lsp: &[i16], ov: &mut Flag) {
    for i in 0..M {
        let mut l_tmp = (st.lsp_mean_save[i] as i32) << 16;
        l_tmp = l_msu(l_tmp, EXPCONST, st.lsp_mean_save[i], ov);
        l_tmp = l_mac(l_tmp, EXPCONST, lsp[i], ov);
        st.lsp_mean_save[i] = round(l_tmp, ov);
    }
}
