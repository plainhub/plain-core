// Adapted from amr-nb 0.2.4 for decoding (see SOURCE.json).
use crate::media::video_coding::amr_nb::basic_op::{Flag, MAX_32, l_mac, max_abs, round};
const UP_SAMP_MAX: i16 = 6;
const L_INTER10: usize = super::L_INTERPOL - 1;
const FIR_SIZE: usize = UP_SAMP_MAX as usize * L_INTER10 + 1;
const B: usize = 8;
pub(crate) const BLOCK_IN: usize = B + 2 * L_INTER10 - 1;
const INTER_6_PRED_LT: [i16; FIR_SIZE] = [
    29443, 28346, 25207, 20449, 14701, 8693, 3143, -1352, -4402, -5865, -5850, -4673, -2783, -672,
    1211, 2536, 3130, 2991, 2259, 1170, 0, -1001, -1652, -1868, -1666, -1147, -464, 218, 756, 1060,
    1099, 904, 550, 135, -245, -514, -634, -602, -451, -231, 0, 191, 308, 340, 296, 198, 78, -36,
    -120, -163, -165, -132, -79, -19, 34, 73, 91, 89, 70, 38, 0,
];
const PHASE_TAPS: [[i16; 2 * L_INTER10]; UP_SAMP_MAX as usize + 1] = {
    let mut t = [[0i16; 2 * L_INTER10]; UP_SAMP_MAX as usize + 1];
    let mut f = 0;
    while f <= UP_SAMP_MAX as usize {
        let mut i = 0;
        while i < L_INTER10 {
            t[f][L_INTER10 - 1 - i] = INTER_6_PRED_LT[f + UP_SAMP_MAX as usize * i];
            t[f][L_INTER10 + i] =
                INTER_6_PRED_LT[UP_SAMP_MAX as usize - f + UP_SAMP_MAX as usize * i];
            i += 1;
        }
        f += 1;
    }
    t
};
const SUM_ABS: [i64; UP_SAMP_MAX as usize + 1] = {
    let mut t = [0i64; UP_SAMP_MAX as usize + 1];
    let mut f = 0;
    while f < t.len() {
        let mut i = 0;
        while i < 2 * L_INTER10 {
            let c = PHASE_TAPS[f][i] as i64;
            t[f] += if c < 0 { -c } else { c };
            i += 1;
        }
        f += 1;
    }
    t
};

#[inline]
fn safe(w: &[i16], sum_abs: i64) -> bool {
    2 * max_abs(w) * sum_abs + 0x8000 <= MAX_32 as i64
}
#[cold]
fn exact(w: &[i16], k: &[i16; 2 * L_INTER10]) -> i16 {
    let ov = &mut false;
    let mut s = 0;
    for i in 0..L_INTER10 {
        s = l_mac(s, w[L_INTER10 - 1 - i], k[L_INTER10 - 1 - i], ov);
        s = l_mac(s, w[L_INTER10 + i], k[L_INTER10 + i], ov);
    }
    round(s, ov)
}
pub(crate) fn pred_lt_3or6(
    exc_buf: &mut [i16],
    exc_off: usize,
    t0: i16,
    mut frac: i16,
    l_subfr: i16,
    flag3: i16,
    _ov: &mut Flag,
) {
    let mut x0 = exc_off as isize - t0 as isize;
    frac = frac.wrapping_neg();
    if flag3 != 0 {
        frac <<= 1;
    }
    if frac < 0 {
        frac += UP_SAMP_MAX;
        x0 -= 1;
    }
    let k = &PHASE_TAPS[frac as usize];
    let sum_abs = SUM_ABS[frac as usize];
    let base = x0 as usize - (L_INTER10 - 1);
    let len = l_subfr as usize;
    let sample = |w: &[i16]| {
        w[..2 * L_INTER10]
            .iter()
            .zip(k)
            .fold(0x0000_4000i32, |s, (&x, &c)| {
                s.wrapping_add(x as i32 * c as i32)
            })
    };
    let mut n = 0;
    let all_safe = t0 as usize >= len + L_INTER10
        && safe(&exc_buf[base..base + len + 2 * L_INTER10 - 1], sum_abs);
    if t0 as usize >= B + L_INTER10 {
        while n + B <= len {
            let (past, out) = exc_buf.split_at_mut(exc_off + n);
            let src: &[i16; BLOCK_IN] = past[base + n..][..BLOCK_IN].try_into().unwrap();
            if all_safe || safe(src, sum_abs) {
                let acc = block_portable(src, k);
                for (o, a) in out[..B].iter_mut().zip(acc) {
                    *o = (a >> 15) as i16;
                }
            } else {
                for (j, o) in out[..B].iter_mut().enumerate() {
                    *o = exact(&src[j..], k);
                }
            }
            n += B;
        }
    }
    let one = |w: &[i16]| {
        if safe(&w[..2 * L_INTER10], sum_abs) {
            (sample(w) >> 15) as i16
        } else {
            exact(w, k)
        }
    };
    for n in n..len {
        exc_buf[exc_off + n] = one(&exc_buf[base + n..]);
    }
}
pub(crate) fn block_portable(src: &[i16; BLOCK_IN], k: &[i16; 2 * L_INTER10]) -> [i32; B] {
    let mut acc = [0x0000_4000i32; B];
    for (t, &c) in k.iter().enumerate() {
        let x: &[i16; B] = src[t..][..B].try_into().unwrap();
        for (a, &v) in acc.iter_mut().zip(x) {
            *a = a.wrapping_add(v as i32 * c as i32);
        }
    }
    acc
}
