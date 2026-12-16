// Adapted from amr-nb 0.2.4 for decoding (see SOURCE.json).
use crate::media::video_coding::amr_nb::basic_op::abs_s;
use crate::media::video_coding::amr_nb::basic_op::{
    Flag, MAX_16, MAX_32, MIN_16, MIN_32, add, div_s, l_add, l_add_energy, l_mac, l_msu, l_mult,
    l_shl, l_shr, l_sub, mpy_32_16, mult, norm_l, norm_s, round, shl, shr, shr_r, sub,
};
pub(crate) use crate::media::video_coding::amr_nb::cnst::CodecMode::{self, *};
use crate::media::video_coding::amr_nb::cnst::{L_FRAME, L_SUBFR, M};
use crate::media::video_coding::amr_nb::math::{log2, log2_norm, pow2};
use crate::media::video_coding::amr_nb::tables::{
    QUA_GAIN_CODE, QUA_GAIN_PITCH, TABLE_GAIN_HIGHRATES, TABLE_GAIN_LOWRATES, TABLE_GAIN_MR475,
};
const NMAX: usize = 9;
pub(crate) fn gmed_n(ind: &[i16], n: i16) -> i16 {
    let n = n as usize;
    let mut tmp = [0i16; NMAX];
    let mut tmp2 = [0i16; NMAX];
    tmp2[..n].copy_from_slice(&ind[..n]);
    let mut ix: i16 = 0;
    for i in 0..n {
        let mut max: i16 = -32767;
        for j in 0..n {
            if tmp2[j] >= max {
                max = tmp2[j];
                ix = j as i16;
            }
        }
        tmp2[ix as usize] = -32768;
        tmp[i] = ix;
    }
    let median_index = tmp[n >> 1];
    ind[median_index as usize]
}
const NPRED: usize = 4;
const MEAN_ENER_MR122: i32 = 783741;
const MIN_ENERGY: i16 = -14336;
const MIN_ENERGY_MR122: i16 = -2381;
const PRED: [i16; NPRED] = [5571, 4751, 2785, 1556];
const PRED_MR122: [i16; NPRED] = [44, 37, 22, 12];
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct GcPredState {
    pub past_qua_en: [i16; 4],
    pub past_qua_en_mr122: [i16; 4],
}
impl Default for GcPredState {
    fn default() -> Self {
        Self {
            past_qua_en: [MIN_ENERGY; 4],
            past_qua_en_mr122: [MIN_ENERGY_MR122; 4],
        }
    }
}
impl GcPredState {
    pub(crate) fn reset(&mut self) {
        *self = Self::default();
    }
}
pub(crate) fn gc_pred(
    st: &GcPredState,
    mode: CodecMode,
    code: &[i16],
    ov: &mut Flag,
) -> (i16, i16, i16, i16) {
    let (mut exp_en, mut frac_en) = (0i16, 0i16);
    let sum: i64 = code[..L_SUBFR]
        .iter()
        .map(|&c| 2 * c as i64 * c as i64)
        .sum();
    let mut ener_code = sum.min(MAX_32 as i64) as i32;
    let (exp_gcode0, frac_gcode0) = if mode == MR122 {
        ener_code = (round(ener_code, ov) as i32 * 26214) << 1;
        let (exp, frac) = log2(ener_code, ov);
        let mut l_temp1 = ((exp as i32) - 30).wrapping_shl(16);
        ener_code = l_temp1.wrapping_add((frac as i32) << 1);
        let mut ener = MEAN_ENER_MR122;
        for i in 0..NPRED {
            l_temp1 = (st.past_qua_en_mr122[i] as i32 * PRED_MR122[i] as i32) << 1;
            ener = l_add(ener, l_temp1, ov);
        }
        l_temp1 = l_sub(ener, ener_code, ov);
        let exp_gcode0 = (l_temp1 >> 17) as i16;
        let l_temp2 = (exp_gcode0 as i32) << 15;
        l_temp1 >>= 2;
        (exp_gcode0, l_temp1.wrapping_sub(l_temp2) as i16)
    } else {
        let exp_code = norm_l(ener_code);
        ener_code = l_shl(ener_code, exp_code, ov);
        let (exp, frac) = log2_norm(ener_code, exp_code);
        let mut l_temp2 = (exp as i32 * -24660) << 1;
        let mut l_tmp = (frac as i32 * -24660) >> 15;
        if l_tmp & 0x0001_0000 != 0 {
            l_tmp |= 0xffff_0000u32 as i32;
        }
        l_tmp <<= 1;
        l_tmp = l_add(l_tmp, l_temp2, ov);
        if mode == MR102 {
            l_temp2 = 16678 << 7;
            l_tmp = l_add(l_tmp, l_temp2, ov);
        } else if mode == MR795 {
            frac_en = (ener_code >> 16) as i16;
            exp_en = -11 - exp_code;
            l_temp2 = 17062 << 7;
            l_tmp = l_add(l_tmp, l_temp2, ov);
        } else if mode == MR74 {
            l_temp2 = 32588 << 6;
            l_tmp = l_add(l_tmp, l_temp2, ov);
        } else if mode == MR67 {
            l_temp2 = 32268 << 6;
            l_tmp = l_add(l_tmp, l_temp2, ov);
        } else {
            l_temp2 = 16678 << 7;
            l_tmp = l_add(l_tmp, l_temp2, ov);
        }
        if l_tmp > 0x001f_ffff {
            *ov = true;
            l_tmp = MAX_32;
        } else if l_tmp < -2097152 {
            *ov = true;
            l_tmp = MIN_32;
        } else {
            l_tmp <<= 10;
        }
        for i in 0..4 {
            l_temp2 = (PRED[i] as i32 * st.past_qua_en[i] as i32) << 1;
            l_tmp = l_add(l_tmp, l_temp2, ov);
        }
        let gcode0 = (l_tmp >> 16) as i16;
        if mode == MR74 {
            l_tmp = (gcode0 as i32 * 5439) << 1;
        } else {
            l_tmp = (gcode0 as i32 * 5443) << 1;
        }
        if l_tmp < 0 {
            l_tmp = !((!l_tmp) >> 8);
        } else {
            l_tmp >>= 8;
        }
        let exp_gcode0 = (l_tmp >> 16) as i16;
        let l_temp1 = if l_tmp < 0 {
            !((!l_tmp) >> 1)
        } else {
            l_tmp >> 1
        };
        l_temp2 = (exp_gcode0 as i32) << 15;
        (exp_gcode0, l_sub(l_temp1, l_temp2, ov) as i16)
    };
    (exp_gcode0, frac_gcode0, exp_en, frac_en)
}
pub(crate) fn gc_pred_update(st: &mut GcPredState, qua_ener_mr122: i16, qua_ener: i16) {
    st.past_qua_en[3] = st.past_qua_en[2];
    st.past_qua_en_mr122[3] = st.past_qua_en_mr122[2];
    st.past_qua_en[2] = st.past_qua_en[1];
    st.past_qua_en_mr122[2] = st.past_qua_en_mr122[1];
    st.past_qua_en[1] = st.past_qua_en[0];
    st.past_qua_en_mr122[1] = st.past_qua_en_mr122[0];
    st.past_qua_en_mr122[0] = qua_ener_mr122;
    st.past_qua_en[0] = qua_ener;
}
fn quarter(av: i16) -> i16 {
    if av < 0 {
        ((av >> 2) as i32 | 0xc000) as i16
    } else {
        av >> 2
    }
}
pub(crate) fn gc_pred_average_limited(st: &GcPredState, ov: &mut Flag) -> (i16, i16) {
    let mut av_pred_en: i16 = 0;
    for i in 0..NPRED {
        av_pred_en = add(av_pred_en, st.past_qua_en_mr122[i], ov);
    }
    av_pred_en = quarter(av_pred_en);
    if av_pred_en < MIN_ENERGY_MR122 {
        av_pred_en = MIN_ENERGY_MR122;
    }
    let ener_avg_mr122 = av_pred_en;
    av_pred_en = 0;
    for i in 0..NPRED {
        av_pred_en = add(av_pred_en, st.past_qua_en[i], ov);
    }
    av_pred_en = quarter(av_pred_en);
    if av_pred_en < MIN_ENERGY {
        av_pred_en = MIN_ENERGY;
    }
    (ener_avg_mr122, av_pred_en)
}
pub(crate) fn d_gain_pitch(mode: CodecMode, index: i16) -> i16 {
    let mut gain = QUA_GAIN_PITCH[index as usize];
    if mode == MR122 {
        gain &= 0xFFFCu16 as i16;
    }
    gain
}
pub(crate) fn d_gain_code(
    pred_state: &mut GcPredState,
    mode: CodecMode,
    index: i16,
    code: &[i16],
    ov: &mut Flag,
) -> i16 {
    let (exp, frac, _exp_inn_en, _frac_inn_en) = gc_pred(pred_state, mode, code, ov);
    let index = index & 31;
    let tbl_tmp = (index + (index << 1)) as usize;
    let p = &QUA_GAIN_CODE[tbl_tmp..tbl_tmp + 3];
    let temp = sub(mode as i16, MR122 as i16, ov);
    let gain_code = if temp == 0 {
        let mut gcode0 = pow2(exp, frac, ov) as i16;
        gcode0 = shl(gcode0, 4, ov);
        shl(mult(gcode0, p[0], ov), 1, ov)
    } else {
        let gcode0 = pow2(14, frac, ov) as i16;
        let mut l_tmp = l_mult(p[0], gcode0, ov);
        l_tmp = l_shr(l_tmp, sub(9, exp, ov), ov);
        (l_tmp >> 16) as i16
    };
    gc_pred_update(pred_state, p[1], p[2]);
    gain_code
}
const MR475_VQ_SIZE: i16 = 256;
pub(crate) fn dec_gain(
    pred_state: &mut GcPredState,
    mode: CodecMode,
    index: i16,
    code: &[i16],
    even_subfr: i16,
    ov: &mut Flag,
) -> (i16, i16) {
    let gain_pit;
    let g_code;
    let qua_ener_mr122;
    let qua_ener;
    let mut index = shl(index, 2, ov);
    if mode == MR102 || mode == MR74 || mode == MR67 {
        let p = &TABLE_GAIN_HIGHRATES[index as usize..];
        gain_pit = p[0];
        g_code = p[1];
        qua_ener_mr122 = p[2];
        qua_ener = p[3];
    } else if mode == MR475 {
        index = index.wrapping_add((1 ^ even_subfr) << 1);
        if index > MR475_VQ_SIZE * 4 - 2 {
            index = MR475_VQ_SIZE * 4 - 2;
        }
        let p = &TABLE_GAIN_MR475[index as usize..];
        gain_pit = p[0];
        g_code = p[1];
        let (mut exp, frac) = log2(g_code as i32, ov);
        exp = exp.wrapping_sub(12);
        let temp1 = shr_r(frac, 5, ov);
        let temp2 = shl(exp, 10, ov);
        qua_ener_mr122 = add(temp1, temp2, ov);
        let mut l_tmp = mpy_32_16(exp, frac, 24660, ov);
        l_tmp = l_shl(l_tmp, 13, ov);
        qua_ener = round(l_tmp, ov);
    } else {
        let p = &TABLE_GAIN_LOWRATES[index as usize..];
        gain_pit = p[0];
        g_code = p[1];
        qua_ener_mr122 = p[2];
        qua_ener = p[3];
    }
    let (exp, frac, _, _) = gc_pred(pred_state, mode, code, ov);
    let gcode0 = pow2(14, frac, ov) as i16;
    let mut l_tmp = l_mult(g_code, gcode0, ov);
    let temp1 = 10i16.wrapping_sub(exp);
    l_tmp = l_shr(l_tmp, temp1, ov);
    let gain_cod = (l_tmp >> 16) as i16;
    gc_pred_update(pred_state, qua_ener_mr122, qua_ener);
    (gain_pit, gain_cod)
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct EcGainPitchState {
    pub pbuf: [i16; 5],
    pub past_gain_pit: i16,
    pub prev_gp: i16,
}
impl Default for EcGainPitchState {
    fn default() -> Self {
        Self {
            pbuf: [1640; 5],
            past_gain_pit: 0,
            prev_gp: 16384,
        }
    }
}
impl EcGainPitchState {
    pub(crate) fn reset(&mut self) {
        *self = Self::default();
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct EcGainCodeState {
    pub gbuf: [i16; 5],
    pub past_gain_code: i16,
    pub prev_gc: i16,
}
impl Default for EcGainCodeState {
    fn default() -> Self {
        Self {
            gbuf: [1; 5],
            past_gain_code: 0,
            prev_gc: 1,
        }
    }
}
impl EcGainCodeState {
    pub(crate) fn reset(&mut self) {
        *self = Self::default();
    }
}
pub(crate) fn ec_gain_code(
    st: &EcGainCodeState,
    pred_state: &mut GcPredState,
    state: i16,
    ov: &mut Flag,
) -> i16 {
    const CDOWN: [i16; 7] = [32767, 32112, 32112, 32112, 32112, 32112, 22937];
    let mut tmp = gmed_n(&st.gbuf, 5);
    if sub(tmp, st.past_gain_code, ov) > 0 {
        tmp = st.past_gain_code;
    }
    tmp = mult(tmp, CDOWN[state as usize], ov);
    let (qua_ener_mr122, qua_ener) = gc_pred_average_limited(pred_state, ov);
    gc_pred_update(pred_state, qua_ener_mr122, qua_ener);
    tmp
}
pub(crate) fn ec_gain_code_update(
    st: &mut EcGainCodeState,
    bfi: i16,
    prev_bf: i16,
    gain_code: &mut i16,
    ov: &mut Flag,
) {
    if bfi == 0 {
        if prev_bf != 0 && sub(*gain_code, st.prev_gc, ov) > 0 {
            *gain_code = st.prev_gc;
        }
        st.prev_gc = *gain_code;
    }
    st.past_gain_code = *gain_code;
    for i in 1..5 {
        st.gbuf[i - 1] = st.gbuf[i];
    }
    st.gbuf[4] = *gain_code;
}
pub(crate) fn ec_gain_pitch(st: &EcGainPitchState, state: i16, ov: &mut Flag) -> i16 {
    const PDOWN: [i16; 7] = [32767, 32112, 32112, 26214, 9830, 6553, 6553];
    let mut tmp = gmed_n(&st.pbuf, 5);
    if sub(tmp, st.past_gain_pit, ov) > 0 {
        tmp = st.past_gain_pit;
    }
    mult(tmp, PDOWN[state as usize], ov)
}
pub(crate) fn ec_gain_pitch_update(
    st: &mut EcGainPitchState,
    bfi: i16,
    prev_bf: i16,
    gain_pitch: &mut i16,
    ov: &mut Flag,
) {
    if bfi == 0 {
        if prev_bf != 0 && sub(*gain_pitch, st.prev_gp, ov) > 0 {
            *gain_pitch = st.prev_gp;
        }
        st.prev_gp = *gain_pitch;
    }
    st.past_gain_pit = *gain_pitch;
    if sub(st.past_gain_pit, 16384, ov) > 0 {
        st.past_gain_pit = 16384;
    }
    for i in 1..5 {
        st.pbuf[i - 1] = st.pbuf[i];
    }
    st.pbuf[4] = st.past_gain_pit;
}
const L_CBGAINHIST: usize = 7;
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct CbGainAverageState {
    pub cb_gain_history: [i16; L_CBGAINHIST],
    pub hang_var: i16,
    pub hang_count: i16,
}
impl CbGainAverageState {
    pub(crate) fn reset(&mut self) {
        *self = Self::default();
    }
}
fn lsp_dev_sum(aver: &[i16; M], lsp: &[i16; M], ov: &mut Flag) -> i16 {
    let mut diff = 0i16;
    for i in 0..M {
        let t = abs_s(sub(aver[i], lsp[i], ov));
        let s1 = norm_s(t) - 1;
        let n = shl(t, s1, ov);
        let s2 = norm_s(aver[i]);
        let q = div_s(n, shl(aver[i], s2, ov));
        let shift = 2 + s1 - s2;
        let r = if shift >= 0 {
            shr(q, shift, ov)
        } else {
            shl(q, -shift, ov)
        };
        diff = add(diff, r, ov);
    }
    diff
}

pub(crate) fn cb_gain_average(
    st: &mut CbGainAverageState,
    mode: CodecMode,
    gain_code: i16,
    lsp: &[i16; M],
    lsp_aver: &[i16; M],
    bfi: i16,
    prev_bf: i16,
    pdfi: i16,
    prev_pdf: i16,
    in_background_noise: i16,
    voiced_hangover: i16,
    ov: &mut Flag,
) -> i16 {
    let mut cb_gain_mix = gain_code;
    for i in 0..L_CBGAINHIST - 1 {
        st.cb_gain_history[i] = st.cb_gain_history[i + 1];
    }
    st.cb_gain_history[L_CBGAINHIST - 1] = gain_code;
    let diff = lsp_dev_sum(lsp_aver, lsp, ov);
    if diff > 5325 {
        st.hang_var = st.hang_var.wrapping_add(1);
    } else {
        st.hang_var = 0;
    }
    if st.hang_var > 10 {
        st.hang_count = 0;
    }
    if mode <= MR67 || mode == MR102 {
        let low_rate = mode == MR475 || mode == MR515 || mode == MR59;
        let tmp_diff = if ((pdfi != 0 && prev_pdf != 0) || bfi != 0 || prev_bf != 0)
            && voiced_hangover > 1
            && in_background_noise != 0
            && low_rate
        {
            diff.wrapping_sub(4506)
        } else {
            diff.wrapping_sub(3277)
        };
        let tmp1 = if tmp_diff > 0 { tmp_diff } else { 0 };
        let mut bg_mix = if 2048 < tmp1 { 8192 } else { shl(tmp1, 2, ov) };
        if st.hang_count < 40 || diff > 5325 {
            bg_mix = 8192;
        }
        let mut l_sum = l_mult(6554, st.cb_gain_history[2], ov);
        for i in 3..L_CBGAINHIST {
            l_sum = l_mac(l_sum, 6554, st.cb_gain_history[i], ov);
        }
        let mut cb_gain_mean = round(l_sum, ov);
        if (bfi != 0 || prev_bf != 0) && in_background_noise != 0 && low_rate {
            l_sum = l_mult(4681, st.cb_gain_history[0], ov);
            for i in 1..L_CBGAINHIST {
                l_sum = l_mac(l_sum, 4681, st.cb_gain_history[i], ov);
            }
            cb_gain_mean = round(l_sum, ov);
        }
        l_sum = l_mult(bg_mix, cb_gain_mix, ov);
        l_sum = l_mac(l_sum, 8192, cb_gain_mean, ov);
        l_sum = l_msu(l_sum, bg_mix, cb_gain_mean, ov);
        cb_gain_mix = round(l_shl(l_sum, 2, ov), ov);
    }
    st.hang_count = st.hang_count.wrapping_add(1);
    cb_gain_mix
}
pub(crate) fn ex_ctrl(
    excitation: &mut [i16],
    exc_energy: i16,
    ex_energy_hist: &[i16],
    voiced_hangover: i16,
    prev_bfi: i16,
    careful_flag: i16,
    ov: &mut Flag,
) -> i16 {
    let mut exc_energy = exc_energy;
    let mut avg_energy = gmed_n(ex_energy_hist, 9);
    let mut prev_energy = shr(add(ex_energy_hist[7], ex_energy_hist[8], ov), 1, ov);
    if ex_energy_hist[8] < prev_energy {
        prev_energy = ex_energy_hist[8];
    }
    if exc_energy < avg_energy && exc_energy > 5 {
        let mut test_energy = shl(prev_energy, 2, ov);
        if voiced_hangover < 7 || prev_bfi != 0 {
            test_energy = sub(test_energy, prev_energy, ov);
        }
        if avg_energy > test_energy {
            avg_energy = test_energy;
        }
        let exp = norm_s(exc_energy);
        exc_energy = shl(exc_energy, exp, ov);
        exc_energy = div_s(16383, exc_energy);
        let mut t0 = l_mult(avg_energy, exc_energy, ov);
        t0 = l_shr(t0, sub(20, exp, ov), ov);
        if t0 > 32767 {
            t0 = 32767;
        }
        let mut scale_factor = t0 as i16;
        if careful_flag != 0 && scale_factor > 3072 {
            scale_factor = 3072;
        }
        for e in excitation[..L_SUBFR].iter_mut() {
            t0 = l_mult(scale_factor, *e, ov);
            t0 = l_shr(t0, 11, ov);
            *e = t0 as i16;
        }
    }
    0
}
const L_ENERGYHIST: usize = 60;
const FRAMEENERGYLIMIT: i16 = 17578;
const LOWERNOISELIMIT: i16 = 20;
const UPPERNOISELIMIT: i16 = 1953;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct BgnScdState {
    pub frame_energy_hist: [i16; L_ENERGYHIST],
    pub bg_hangover: i16,
}
impl Default for BgnScdState {
    fn default() -> Self {
        Self {
            frame_energy_hist: [0; L_ENERGYHIST],
            bg_hangover: 0,
        }
    }
}
impl BgnScdState {
    pub(crate) fn reset(&mut self) {
        *self = Self::default();
    }
}
pub(crate) fn bgn_scd(
    st: &mut BgnScdState,
    ltp_gain_hist: &[i16],
    speech: &[i16],
    voiced_hangover: &mut i16,
    ov: &mut Flag,
) -> i16 {
    let s = l_add_energy(&speech[..L_FRAME], ov);
    let curr_energy = if s > 0x1fff_ffff {
        MAX_16
    } else {
        (s >> 14) as i16
    };
    let mut frame_energy_min: i16 = 32767;
    for i in (0..L_ENERGYHIST).rev() {
        if st.frame_energy_hist[i] < frame_energy_min {
            frame_energy_min = st.frame_energy_hist[i];
        }
    }
    let l_temp = (frame_energy_min as i32) << 4;
    let noise_floor = if l_temp != (l_temp as i16) as i32 {
        if l_temp > 0 { MAX_16 } else { MIN_16 }
    } else {
        l_temp as i16
    };
    let mut max_energy = st.frame_energy_hist[0];
    for i in (1..=L_ENERGYHIST - 5).rev() {
        if max_energy < st.frame_energy_hist[i] {
            max_energy = st.frame_energy_hist[i];
        }
    }
    let mut max_energy_last_part = st.frame_energy_hist[2 * L_ENERGYHIST / 3];
    for i in 2 * L_ENERGYHIST / 3 + 1..L_ENERGYHIST {
        if max_energy_last_part < st.frame_energy_hist[i] {
            max_energy_last_part = st.frame_energy_hist[i];
        }
    }
    if max_energy > LOWERNOISELIMIT
        && curr_energy < FRAMEENERGYLIMIT
        && curr_energy > LOWERNOISELIMIT
        && (curr_energy < noise_floor || max_energy_last_part < UPPERNOISELIMIT)
    {
        if st.bg_hangover as i32 + 1 > 30 {
            st.bg_hangover = 30;
        } else {
            st.bg_hangover += 1;
        }
    } else {
        st.bg_hangover = 0;
    }
    let inbg_noise: i16 = if st.bg_hangover > 1 { 1 } else { 0 };
    for i in 0..L_ENERGYHIST - 1 {
        st.frame_energy_hist[i] = st.frame_energy_hist[i + 1];
    }
    st.frame_energy_hist[L_ENERGYHIST - 1] = curr_energy;
    let ltp_limit: i16 = if st.bg_hangover > 15 {
        16383
    } else if st.bg_hangover > 8 {
        15565
    } else {
        13926
    };
    let mut prev_voiced = gmed_n(&ltp_gain_hist[4..], 5) > ltp_limit;
    if st.bg_hangover > 20 {
        prev_voiced = gmed_n(ltp_gain_hist, 9) > ltp_limit;
    }
    if prev_voiced {
        *voiced_hangover = 0;
    } else {
        let temp = voiced_hangover.wrapping_add(1);
        *voiced_hangover = if temp > 10 { 10 } else { temp };
    }
    inbg_noise
}
