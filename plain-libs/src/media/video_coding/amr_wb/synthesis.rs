// Adapted from amr-wb 0.4.4 for decoding (see SOURCE.json).
use crate::media::video_coding::amr_wb::basic_op::*;
use crate::media::video_coding::amr_wb::cnst::{
    L_SUBFR, L_SUBFR16K, M, M16K, NBBITS_7K, NBBITS_24K, PREEMPH_FAC,
};
use crate::media::video_coding::amr_wb::dtx::SPEECH;
use crate::media::video_coding::amr_wb::excitation::noise_gen_amrwb;
use crate::media::video_coding::amr_wb::lpc::{isf_extrapolation, isp_az, weight_amrwb_lpc};
use crate::media::video_coding::amr_wb::tables::{FIR_6K_7K, FIR_7K, FIR_UP, HP_GAIN};
const L_FILT: usize = 12;
pub(crate) const L_FIR: usize = 30;
#[derive(Clone)]
pub(crate) struct SynthState {
    pub mem_syn_hi: [i16; M],
    pub mem_syn_lo: [i16; M],
    pub mem_deemph: i16,
    pub mem_sig_out: [i16; 6],
    pub mem_oversamp: [i16; 2 * L_FILT],
    pub mem_syn_hf: [i16; M16K],
    pub mem_hf: [i16; L_FIR],
    pub mem_hf3: [i16; L_FIR],
    pub mem_hp400: [i16; 6],
    pub seed2: i16,
}
impl Default for SynthState {
    fn default() -> Self {
        Self {
            mem_syn_hi: [0; M],
            mem_syn_lo: [0; M],
            mem_deemph: 0,
            mem_sig_out: [0; 6],
            mem_oversamp: [0; 2 * L_FILT],
            mem_syn_hf: [0; M16K],
            mem_hf: [0; L_FIR],
            mem_hf3: [0; L_FIR],
            mem_hp400: [0; 6],
            seed2: 0,
        }
    }
}

#[inline]
fn syn_filt_32_then(
    a: &[i16],
    m: usize,
    exc: &[i16],
    q_new: i16,
    hi: &mut [i16],
    lo: &mut [i16],
    lg: usize,
    post: impl FnMut(usize, &[i32; B], &[i32; B]),
) -> bool {
    let s = norm_s(a[0]) - 2;
    let a0 = shl_int16(a[0], -(4 + q_new));
    if m == M && lg.is_multiple_of(B) {
        let sum_a: i64 = a[1..=M].iter().map(|&c| (c as i64).abs()).sum();
        let lmax = max_abs(&lo[..M]).max(4095);
        let fixed = 2 * lmax * sum_a / 4096 + 1 + 2 * max_abs(&exc[..lg]) * (a0 as i64).abs();
        if 2 * lmax * sum_a < 1 << 31 && fixed + 2 * max_abs(&hi[..M]) * sum_a < 1 << 31 {
            syn32_fast(a, a0, s, exc, hi, lo, lg, post);
            if fixed + 2 * max_abs(&hi[..M + lg]) * sum_a < 1 << 31 {
                return true;
            }
        }
    }
    for i in 0..lg {
        let n = m + i;
        let mut l = 0i32;
        for j in 1..=m {
            l = msu_16by16_from_int32(l, lo[n - j], a[j]);
        }
        l >>= 12;
        l = mac_16by16_to_int32(l, exc[i], a0);
        for j in 1..=m {
            l = msu_16by16_from_int32(l, hi[n - j], a[j]);
        }
        l = shl_int32(l, 3 + s);
        hi[n] = extract_h(l);
        lo[n] = msu_16by16_from_int32(l >> 4, hi[n], 2048) as i16;
    }
    false
}

#[inline]
fn max_abs(v: &[i16]) -> i64 {
    v.iter().map(|&x| (x as i32).abs()).max().unwrap_or(0) as i64
}
const B: usize = 8;

#[inline]
fn hist_coefs<const N: usize>(a: &[i16]) -> [[i32; B]; N] {
    std::array::from_fn(|j| {
        std::array::from_fn(|i| if j >= i { 2 * a[N + i - j] as i32 } else { 0 })
    })
}

#[inline]
fn hist_terms<const N: usize>(acc: &mut [i32; B], c: &[[i32; B]; N], h: &[i16; N]) {
    for (cj, &hj) in c.iter().zip(h) {
        for (s, &cji) in acc.iter_mut().zip(cj) {
            *s = s.wrapping_sub(cji.wrapping_mul(hj as i32));
        }
    }
}

#[inline]
fn syn32_fast(
    a: &[i16],
    a0: i16,
    s: i16,
    exc: &[i16],
    hi: &mut [i16],
    lo: &mut [i16],
    lg: usize,
    mut post: impl FnMut(usize, &[i32; B], &[i32; B]),
) {
    let c = hist_coefs::<M>(a);
    let a2: [i32; B] = std::array::from_fn(|k| 2 * a[k] as i32);
    for n0 in (0..lg).step_by(B) {
        let mut acc_lo = [0i32; B];
        let mut acc_hi: [i32; B] = std::array::from_fn(|i| 2 * exc[n0 + i] as i32 * a0 as i32);
        hist_terms::<M>(&mut acc_lo, &c, lo[n0..n0 + M].try_into().unwrap());
        hist_terms::<M>(&mut acc_hi, &c, hi[n0..n0 + M].try_into().unwrap());
        let (mut yh, mut yl) = ([0i32; B], [0i32; B]);
        for m in 0..B {
            let (mut sl, mut sh) = (acc_lo[m], acc_hi[m]);
            for k in (1..=m).rev() {
                sl = sl.wrapping_sub(a2[k].wrapping_mul(yl[m - k]));
                sh = sh.wrapping_sub(a2[k].wrapping_mul(yh[m - k]));
            }
            let l = shl_int32((sl >> 12).wrapping_add(sh), 3 + s);
            yh[m] = l >> 16;
            yl[m] = (l >> 4) - (yh[m] << 12);
        }
        for m in 0..B {
            hi[M + n0 + m] = yh[m] as i16;
            lo[M + n0 + m] = yl[m] as i16;
        }
        post(n0, &yh, &yl);
    }
}

#[inline] // into simd::decode's AVX2 copy
pub(crate) fn wb_syn_filt(a: &[i16], xy: &mut [i16], mem: &mut [i16]) {
    let m = a.len() - 1;
    let lg = xy.len();
    let s = norm_s(a[0]) - 2;
    let a0 = a[0] >> 1;
    let mut yy = [0i16; M16K + L_SUBFR16K];
    yy[..m].copy_from_slice(mem);
    let sum_a: i64 = a[1..].iter().map(|&c| (c as i64).abs()).sum();
    let fixed = 2 * max_abs(xy) * (a0 as i64).abs();
    if lg.is_multiple_of(B) && lg <= L_SUBFR16K && fixed + 2 * max_abs(mem) * sum_a < 1 << 31 {
        let mut x = [0i16; L_SUBFR16K];
        x[..lg].copy_from_slice(xy);
        match m {
            M => wb_syn_fast::<M>(a, a0, s, xy, &mut yy),
            M16K => wb_syn_fast::<M16K>(a, a0, s, xy, &mut yy),
            _ => unreachable!("order {m}"),
        }
        if fixed + 2 * max_abs(xy) * sum_a < 1 << 31 {
            mem.copy_from_slice(&xy[lg - m..]);
            return;
        }
        xy.copy_from_slice(&x[..lg]);
    }
    for n in 0..lg {
        let mut l = mul_16by16_to_int32(xy[n], a0);
        for j in 1..=m {
            l = msu_16by16_from_int32(l, a[j], yy[m + n - j]);
        }
        let y = amr_wb_round(shl_int32(l, 3 + s));
        yy[m + n] = y;
        xy[n] = y;
    }
    mem.copy_from_slice(&xy[lg - m..]);
}
pub(crate) fn wb_syn_fast<const N: usize>(
    a: &[i16],
    a0: i16,
    s: i16,
    xy: &mut [i16],
    yy: &mut [i16],
) {
    let c = hist_coefs::<N>(a);
    let a2: [i32; B] = std::array::from_fn(|k| 2 * a[k] as i32);
    for (n0, xb) in (0..).step_by(B).zip(xy.as_chunks_mut::<B>().0) {
        let mut acc: [i32; B] = std::array::from_fn(|i| 2 * xb[i] as i32 * a0 as i32);
        hist_terms::<N>(&mut acc, &c, yy[n0..n0 + N].try_into().unwrap());
        let mut y = [0i32; B];
        for m in 0..B {
            let mut l = acc[m];
            for k in (1..=m).rev() {
                l = l.wrapping_sub(a2[k].wrapping_mul(y[m - k]));
            }
            y[m] = amr_wb_round(shl_int32(l, 3 + s)) as i32;
        }
        for m in 0..B {
            xb[m] = y[m] as i16;
            yy[N + n0 + m] = y[m] as i16;
        }
    }
}

#[inline]
fn deemph_step(x_hi: i16, x_lo: i16, mu: i16, mem: &mut i16) -> i16 {
    let mut l = mac_16by16_to_int32((x_hi as i32) << 16, x_lo, 8);
    l = shl_int32(l, 3);
    let v = l as i64 + 2 * (*mem as i64 * (mu >> 1) as i64);
    *mem = ((2 * v + 0x8000) >> 16).clamp(-32768, 32767) as i16;
    *mem
}

#[inline]
fn hp50_step(mem: &mut [i16; 6], x: i16) -> i16 {
    const A1: i16 = 16211;
    const A2: i16 = -8021;
    const B: [i16; 3] = [4053, -8106, 4053];
    let [y2_hi, y2_lo, y1_hi, y1_lo, x0, x1] = *mem;
    let (x2, x1, x0) = (x1, x0, x);
    const _: () = {
        let lo_max = ((1 << 15) * (A1 as i64 - A2 as i64) + 8192) >> 14;
        let p3_max = lo_max + 65536 * (A1 as i64 - A2 as i64 + B[0] as i64);
        assert!(p3_max < 1 << 31 && 65536 * (B[2] as i64).abs() < 3 << 29);
    };
    let off = 2 * (y2_hi as i64 * A2 as i64 + x0 as i64 * B[0] as i64)
        + 2 * (x1 as i64 * B[1] as i64 + x2 as i64 * B[2] as i64);
    let lo = fxp_mac_16by16(y2_lo, A2, fxp_mac_16by16(y1_lo, A1, 8192)) >> 14;
    let s = lo as i64 + off + 2 * (y1_hi as i64 * A1 as i64);
    let l = (4 * s).clamp(i32::MIN as i64, i32::MAX as i64) as i32;
    let (hi, lo) = int32_to_dpf(l);
    *mem = [y1_hi, y1_lo, hi, lo, x0, x1];
    amr_wb_shl1_round(l)
}

#[inline]
fn hp400_step(mem: &mut [i16; 6], x: i16) -> i16 {
    let [y2_hi, y2_lo, y1_hi, y1_lo, x0, x1] = *mem;
    let mut l1 = fxp_mac_16by16(y1_lo, 29280, 8192);
    let mut l2 = fxp_mul_16by16(y1_hi, 29280);
    l1 = fxp_mac_16by16(y2_lo, -14160, l1);
    l2 = fxp_mac_16by16(y2_hi, -14160, l2);
    let (x2, x1, x0) = (x1, x0, x);
    l2 = fxp_mac_16by16(x2, 915, l2);
    l2 = fxp_mac_16by16(x1, -1830, l2);
    l2 = fxp_mac_16by16(x0, 915, l2);
    l1 = (l1 >> 13).wrapping_add(l2.wrapping_shl(2));
    let hi = (l1 >> 16) as i16;
    let lo = (l1.wrapping_sub((hi as i32) << 16) >> 1) as i16;
    *mem = [y1_hi, y1_lo, hi, lo, x0, x1];
    (l1.wrapping_add(0x8000) >> 16) as i16
}

#[inline]
fn lf_synthesis(
    aq: &[i16],
    exc: &[i16],
    q_new: i16,
    synth: &mut [i16; L_SUBFR],
    synth400: &mut [i16; L_SUBFR],
    st: &mut SynthState,
) {
    let mut hi = [0i16; M + L_SUBFR];
    let mut lo = [0i16; M + L_SUBFR];
    hi[..M].copy_from_slice(&st.mem_syn_hi);
    lo[..M].copy_from_slice(&st.mem_syn_lo);
    type Mems = (i16, [i16; 6], [i16; 6]);
    let step = |(md, m50, m400): &mut Mems, x_hi: i16, x_lo: i16| {
        let s50 = hp50_step(m50, deemph_step(x_hi, x_lo, PREEMPH_FAC, md));
        (s50, hp400_step(m400, s50))
    };
    let mems: Mems = (st.mem_deemph, st.mem_sig_out, st.mem_hp400);
    let mut mm = mems;
    let fused = syn_filt_32_then(
        aq,
        M,
        exc,
        q_new,
        &mut hi,
        &mut lo,
        L_SUBFR,
        |n0, yh, yl| {
            for m in 0..B {
                (synth[n0 + m], synth400[n0 + m]) = step(&mut mm, yh[m] as i16, yl[m] as i16);
            }
        },
    );
    if !fused {
        mm = mems;
        for i in 0..L_SUBFR {
            (synth[i], synth400[i]) = step(&mut mm, hi[M + i], lo[M + i]);
        }
    }
    (st.mem_deemph, st.mem_sig_out, st.mem_hp400) = mm;
    st.mem_syn_hi.copy_from_slice(&hi[L_SUBFR..]);
    st.mem_syn_lo.copy_from_slice(&lo[L_SUBFR..]);
}
pub(crate) fn oversamp_12k8_to_16k(
    sig12k8: &[i16; L_SUBFR],
    sig16k: &mut [i16],
    mem: &mut [i16; 2 * L_FILT],
) {
    let mut signal = [0i16; OVERSAMP_IN];
    signal[..2 * L_FILT].copy_from_slice(mem);
    signal[2 * L_FILT..].copy_from_slice(sig12k8);
    let out: &mut [i16; L_SUBFR16K] = (&mut sig16k[..L_SUBFR16K]).try_into().unwrap();
    oversamp_interpolate_portable(&signal, out);
    for m in 0..L_SUBFR16K / 5 {
        out[5 * m] = signal[L_FILT + 4 * m];
    }
    mem.copy_from_slice(&signal[L_SUBFR..L_SUBFR + 2 * L_FILT]);
}
pub(crate) const OVERSAMP_IN: usize = 2 * L_FILT + L_SUBFR;

#[inline]
pub(crate) fn oversamp_interpolate_portable(
    signal: &[i16; OVERSAMP_IN],
    sig16k: &mut [i16; L_SUBFR16K],
) {
    const N: usize = L_SUBFR16K / 5;
    let ph: [[i16; 22]; 4] = std::array::from_fn(|r| std::array::from_fn(|q| signal[4 * q + r]));
    for p in 1..5 {
        let fir = &FIR_UP[(p - 1) * 24..p * 24];
        let mut acc = [0x2000i32; N];
        for (t, &c) in fir.iter().enumerate() {
            let r = p + t; // 1 + d + t
            let w: &[i16; N] = ph[r % 4][r / 4..r / 4 + N].try_into().unwrap();
            for (s, &v) in acc.iter_mut().zip(w) {
                *s = fxp_mac_16by16(v, c, *s);
            }
        }
        for (m, &s) in acc.iter().enumerate() {
            sig16k[5 * m + p] = (shl_int32(s, 2) >> 16) as i16;
        }
    }
}

#[inline] // into simd::decode's AVX2 copy
fn fir31(x: &[i16; L_FIR + L_SUBFR16K + 1], fir: &[i16; L_FIR + 1], out: &mut [i16; L_SUBFR16K]) {
    let abs_sum: i64 = fir.iter().map(|&c| (c as i64).abs()).sum();
    let max = x.iter().map(|&v| (v as i64).abs()).max().unwrap();
    let fir32: [i16; L_FIR + 2] = std::array::from_fn(|k| if k <= L_FIR { fir[k] } else { 0 });
    if 2 * max * abs_sum < 1 << 31 {
        crate::media::video_coding::amr_wb::synthesis::fir32_portable::<L_SUBFR16K, 15>(
            x, &fir32, out,
        );
        return;
    }
    for (n, o) in out.iter_mut().enumerate() {
        let w = &x[n..n + L_FIR + 1];
        let l = w
            .iter()
            .zip(fir)
            .fold(0, |l, (&a, &c)| mac_16by16_to_int32(l, a, c));
        *o = amr_wb_round(l);
    }
}

#[inline]
pub(crate) fn fir32_portable<const NO: usize, const SH: i32>(
    x: &[i16],
    c: &[i16; L_FIR + 2],
    out: &mut [i16; NO],
) {
    let mut acc = [0i32; NO];
    for (k, &c) in c.iter().enumerate() {
        let w: &[i16; NO] = x[k..k + NO].try_into().unwrap();
        for (s, &v) in acc.iter_mut().zip(w) {
            *s = s.wrapping_add(v as i32 * c as i32);
        }
    }
    for (o, &l) in out.iter_mut().zip(&acc) {
        *o = (l.wrapping_add(1 << (SH - 1)) >> SH).clamp(-32768, 32767) as i16;
    }
}
pub(crate) fn band_pass_6k_7k(signal: &mut [i16; L_SUBFR16K], mem: &mut [i16; L_FIR]) {
    let fir: [i16; L_FIR + 1] = std::array::from_fn(|k| FIR_6K_7K[k.min(L_FIR - k)]);
    let mut x = [0i16; L_FIR + L_SUBFR16K + 1];
    x[..L_FIR].copy_from_slice(mem);
    for (d, &s) in x[L_FIR..].iter_mut().zip(signal.iter()) {
        *d = s >> 2;
    }
    fir31(&x, &fir, signal);
    mem.copy_from_slice(&x[L_SUBFR16K..L_SUBFR16K + L_FIR]);
}
pub(crate) fn low_pass_filt_7k(signal: &mut [i16; L_SUBFR16K], mem: &mut [i16; L_FIR]) {
    let mut x = [0i16; L_FIR + L_SUBFR16K + 1];
    x[..L_FIR].copy_from_slice(mem);
    x[L_FIR..L_FIR + L_SUBFR16K].copy_from_slice(signal);
    fir31(&x, &FIR_7K, signal);
    mem.copy_from_slice(&x[L_SUBFR16K..L_SUBFR16K + L_FIR]);
}
fn noise_block(hf: &mut [i16; L_SUBFR16K], seed: &mut i16) {
    const J: (i16, i16) = {
        let (mut a, mut c, mut k) = (1i16, 0i16, 0);
        while k < 8 {
            (a, c) = (
                a.wrapping_mul(31821),
                c.wrapping_mul(31821).wrapping_add(13849),
            );
            k += 1;
        }
        (a, c)
    };
    let mut lane = [0i16; 8];
    for v in lane.iter_mut() {
        *v = noise_gen_amrwb(seed);
    }
    for (b, blk) in hf.as_chunks_mut::<8>().0.iter_mut().enumerate() {
        if b > 0 {
            for s in lane.iter_mut() {
                *s = s.wrapping_mul(J.0).wrapping_add(J.1);
            }
        }
        for (o, &s) in blk.iter_mut().zip(&lane) {
            *o = s >> 3;
        }
    }
    *seed = lane[7];
}
fn tilt_energies(synth: &[i16; L_SUBFR]) -> (i32, i32) {
    let e: u64 = synth.iter().map(|&v| (v as i32 * v as i32) as u64).sum();
    if 2 * e < MAX_32 as u64 {
        let c = synth
            .windows(2)
            .map(|w| w[0] as i32 * w[1] as i32)
            .sum::<i32>();
        ((1 + 2 * e) as i32, 1 + 2 * c)
    } else {
        let l2 = (1..L_SUBFR).fold(1, |l2, i| mac_16by16_to_int32(l2, synth[i], synth[i - 1]));
        (MAX_32, l2)
    }
}

#[inline] // into simd::decode's AVX2 copy
pub(crate) fn synthesis_amr_wb(
    aq: &[i16],
    exc: &mut [i16],
    q_new: i16,
    synth16k: &mut [i16],
    prms: i16,
    hf_isf: &mut [i16; M16K],
    nb_bits: i16,
    new_dtx_state: i16,
    st: &mut SynthState,
    vad_hist: i16,
    bfi: bool,
) {
    let mut synth = [0i16; L_SUBFR];
    let mut hf = [0i16; L_SUBFR16K];
    let mut synth400 = [0i16; L_SUBFR];
    lf_synthesis(aq, exc, q_new, &mut synth, &mut synth400, st);
    oversamp_12k8_to_16k(&synth, synth16k, &mut st.mem_oversamp);
    noise_block(&mut hf, &mut st.seed2);
    for v in exc[..L_SUBFR].iter_mut() {
        *v = crate::media::video_coding::amr_wb::excitation::shr3_round(*v);
    }
    let q_new = q_new.wrapping_sub(3);
    let (mut exp_ener, mut exp) = (0i16, 0i16);
    let ener = extract_h(dot_product12(
        &exc[..L_SUBFR],
        &exc[..L_SUBFR],
        &mut exp_ener,
    ));
    exp_ener = exp_ener.wrapping_sub(q_new.wrapping_shl(1));
    let mut tmp = extract_h(dot_product12(&hf, &hf, &mut exp));
    if tmp > ener {
        tmp >>= 1;
        exp += 1;
    }
    let mut l = l_deposit_h(div_16by16(tmp, ener));
    exp = exp.wrapping_sub(exp_ener);
    one_ov_sqrt_norm(&mut l, &mut exp);
    let l = shl_int32(l, exp.wrapping_add(1));
    let tmp = (l >> 16) as i16;
    for v in hf.iter_mut() {
        *v = (fxp_mul_16by16(*v, tmp) >> 15) as i16;
    }
    let (l, l2) = tilt_energies(&synth400);
    let exp = normalize_amr_wb(l);
    let ener = (l.wrapping_shl(exp as u32) >> 16) as i16;
    let tmp = (l2.wrapping_shl(exp as u32) >> 16) as i16;
    let fac = if tmp > 0 { div_16by16(tmp, ener) } else { 0 };
    let gain1 = 32767 - fac;
    let gain2 = shl_int16(mult_int16(gain1, 20480), 1);
    let mut tmp = if vad_hist > 0 {
        gain2.wrapping_sub(1)
    } else {
        gain1.wrapping_sub(1)
    };
    if tmp != 0 {
        tmp = tmp.wrapping_add(1);
    }
    if tmp < 3277 {
        tmp = 3277;
    }
    if nb_bits >= NBBITS_24K && !bfi {
        let g = HP_GAIN[prms as usize];
        for v in hf.iter_mut() {
            *v = mult_int16(*v, g).wrapping_shl(1);
        }
    } else {
        for v in hf.iter_mut() {
            *v = mult_int16(*v, tmp);
        }
    }
    let mut ap = [0i16; M16K + 1];
    if nb_bits <= NBBITS_7K && new_dtx_state == SPEECH {
        let mut hf_a = [0i16; M16K + 1];
        isf_extrapolation(hf_isf);
        isp_az(hf_isf, &mut hf_a, false);
        weight_amrwb_lpc(&hf_a, &mut ap, 29491);
        wb_syn_filt(&ap, &mut hf, &mut st.mem_syn_hf);
    } else {
        weight_amrwb_lpc(&aq[..M + 1], &mut ap[..M + 1], 19661);
        wb_syn_filt(&ap[..M + 1], &mut hf, &mut st.mem_syn_hf[M16K - M..]);
    }
    band_pass_6k_7k(&mut hf, &mut st.mem_hf);
    if nb_bits >= NBBITS_24K {
        low_pass_filt_7k(&mut hf, &mut st.mem_hf3);
    }
    for (s, &h) in synth16k[..L_SUBFR16K].iter_mut().zip(&hf) {
        *s = add_int16(*s, h);
    }
}
