// Adapted from amr-nb 0.2.4 for decoding (see SOURCE.json).
use super::M;
use crate::media::video_coding::amr_nb::basic_op::{
    l_mac, l_msu, l_mult, l_shl, max_abs, round, sum_abs,
};
const MAX_LG: usize = 160;
pub(crate) fn syn_filt(
    a: &[i16],
    x: &[i16],
    y: &mut [i16],
    lg: usize,
    mem: &mut [i16],
    update: bool,
) -> bool {
    debug_assert!((M..=MAX_LG).contains(&lg));
    let a = &a[..=M];
    let len = lg;
    let (a0, sa) = ((a[0] as i64).abs(), sum_abs(&a[1..]));
    let ok = syn_fast(a, &x[..len], &mut y[..len], &mem[..M])
        && ((a0 + sa) << 15 < 1 << 30 || {
            let ym = max_abs(&y[..len]).max(max_abs(&mem[..M]));
            a0 * max_abs(&x[..len]) + sa * ym < 1 << 30
        });
    let ov = if ok {
        false
    } else {
        syn_exact(a, &x[..len], &mut y[..len], &mem[..M])
    };
    if update {
        mem[..M].copy_from_slice(&y[lg - M..lg]);
    }
    ov
}
fn syn_fast(a: &[i16], x: &[i16], y: &mut [i16], mem: &[i16]) -> bool {
    const B: usize = 8;
    let t = syn_tab(a.try_into().unwrap());
    let mut old = [0i16; 2 * B];
    old[..M].copy_from_slice(&mem[..M]);
    let (xc, xr) = x.as_chunks::<B>();
    let (yc, yr) = y.as_chunks_mut::<B>();
    let mut bad = syn_blocks_portable(&t, &old, xc, yc);
    if !xr.is_empty() {
        let mut h = [0i16; M + MAX_LG];
        let n = xc.len() * B;
        h[..M].copy_from_slice(&mem[..M]);
        h[M..M + n].copy_from_slice(yc.as_flattened());
        old[..M].copy_from_slice(&h[n..n + M]);
        let mut xt = [[0i16; B]];
        xt[0][..xr.len()].copy_from_slice(xr);
        let mut yt = [[0i16; B]];
        bad |= syn_blocks_portable(&t, &old, &xt, &mut yt);
        yr.copy_from_slice(&yt[0][..yr.len()]);
    }
    bad == 0
}
fn syn_tab(a: &[i16; M + 1]) -> SynTab {
    let pair = |lo: i16, hi: i16| (lo as u16 as u32 | (hi as u16 as u32) << 16) as i32;
    let col = |j: usize, i: usize| {
        let k = i + M - j;
        if (3..=M).contains(&k) { a[k] } else { 0 }
    };
    SynTab {
        colp: core::array::from_fn(|q| {
            core::array::from_fn(|i| pair(col(2 * q, i), col(2 * q + 1, i)))
        }),
        upd: core::array::from_fn(|m| {
            core::array::from_fn(|i| if i >= m + 3 { pair(a[i - m], 0) } else { 0 })
        }),
        a0x: pair(a[0], 0x800),
        a1: a[1] as i32,
        a2: a[2] as i32,
    }
}
pub(crate) struct SynTab {
    pub(crate) colp: [[i32; 8]; 5],
    pub(crate) upd: [[i32; 8]; 5],
    pub(crate) a0x: i32,
    pub(crate) a1: i32,
    pub(crate) a2: i32,
}

#[inline]
pub(crate) fn syn_out_of_range(s: i32) -> u32 {
    (s.wrapping_add(134_217_728 - 2048) as u32 >= 0x0fff_ffff - 2048) as u32
}
pub(crate) fn syn_blocks_portable(
    t: &SynTab,
    old: &[i16; 16],
    x: &[[i16; 8]],
    y: &mut [[i16; 8]],
) -> u32 {
    let (lo, hi) = (|w: i32| w as i16 as i32, |w: i32| (w >> 16) as i16 as i32);
    let mut old: [i16; M] = old[..M].try_into().unwrap();
    let mut bad = 0u32;
    for (xb, yo) in x.iter().zip(y) {
        let mut acc: [i32; 8] =
            core::array::from_fn(|i| (xb[i] as i32 * lo(t.a0x)).wrapping_add(hi(t.a0x)));
        for (q, cq) in t.colp.iter().enumerate() {
            let (o0, o1) = (old[2 * q] as i32, old[2 * q + 1] as i32);
            for (s, &c) in acc.iter_mut().zip(cq) {
                *s = s.wrapping_sub((lo(c) * o0).wrapping_add(hi(c) * o1));
            }
        }
        let (mut p2, mut p1) = (old[M - 2] as i32, old[M - 1] as i32);
        for m in 0..8 {
            let s = acc[m]
                .wrapping_sub(t.a2.wrapping_mul(p2))
                .wrapping_sub(t.a1.wrapping_mul(p1));
            bad |= syn_out_of_range(s);
            let v = (s >> 12).clamp(i16::MIN as i32, i16::MAX as i32) as i16;
            yo[m] = v;
            if m < 5 {
                for (s, &c) in acc.iter_mut().zip(&t.upd[m]) {
                    *s = s.wrapping_sub(lo(c) * v as i32);
                }
            }
            (p2, p1) = (p1, v as i32);
        }
        old.copy_within(8.., 0);
        old[M - 8..].copy_from_slice(yo);
    }
    bad
}
#[cold]
fn syn_exact(a: &[i16], x: &[i16], y: &mut [i16], mem: &[i16]) -> bool {
    let mut ov = false;
    let mut buf = [0i16; M + MAX_LG];
    buf[..M].copy_from_slice(&mem[..M]);
    for (n, &xn) in x.iter().enumerate() {
        let mut s = l_mult(xn, a[0], &mut ov);
        for j in 1..=M {
            s = l_msu(s, a[j], buf[M + n - j], &mut ov);
        }
        let t = l_shl(s, 3, &mut ov);
        ov |= t != s << 3; // L_shl saturated (our l_shl doesn't flag)
        buf[M + n] = round(t, &mut ov);
    }
    y.copy_from_slice(&buf[M..M + x.len()]);
    ov
}
pub(crate) fn residu(a: &[i16], x: &[i16], y: &mut [i16], lg: usize) {
    let a = &a[..=M];
    let first = 0;
    if sum_abs(a) * max_abs(&x[first..M + lg]) >= 1 << 30 {
        let ov = &mut false;
        for n in first..lg {
            let mut s = l_mult(x[M + n], a[0], ov);
            for j in 1..=M {
                s = l_mac(s, a[j], x[M + n - j], ov);
            }
            y[n] = round(l_shl(s, 3, ov), ov);
        }
        return;
    }
    let mut n = first;
    let a11: &[i16; M + 1] = a.try_into().unwrap();
    while n + 8 <= lg {
        let w: &[i16; M + 8] = x[n..n + M + 8].try_into().unwrap();
        store_q12(&residu_block_portable(a11, w), &mut y[n..n + 8]);
        n += 8;
    }
    if n + 4 <= lg {
        block::<4>(a, x, y, n);
        n += 4;
    }
    while n < lg {
        block::<1>(a, x, y, n);
        n += 1;
    }
}
fn block<const B: usize>(a: &[i16], x: &[i16], y: &mut [i16], n: usize) {
    store_q12(&block_acc::<B>(a, x, n), &mut y[n..n + B]);
}
fn store_q12(acc: &[i32], y: &mut [i16]) {
    for (o, &s) in y.iter_mut().zip(acc) {
        *o = (s >> 12).clamp(i16::MIN as i32, i16::MAX as i32) as i16;
    }
}
fn block_acc<const B: usize>(a: &[i16], x: &[i16], n: usize) -> [i32; B] {
    let mut acc = [0x800i32; B];
    for (k, &c) in a.iter().enumerate() {
        let xs: &[i16; B] = x[M + n - k..][..B].try_into().unwrap();
        for (s, &v) in acc.iter_mut().zip(xs) {
            *s = s.wrapping_add(c as i32 * v as i32);
        }
    }
    acc
}
pub(crate) fn residu_block_portable(a: &[i16; M + 1], w: &[i16; M + 8]) -> [i32; 8] {
    block_acc::<8>(a, w, 0)
}
pub(crate) fn weight_ai(a: &[i16], fac: &[i16], a_exp: &mut [i16]) {
    let ov = &mut false;
    a_exp[0] = a[0];
    for i in 1..=M {
        a_exp[i] = round(l_mult(a[i], fac[i - 1], ov), ov);
    }
}
