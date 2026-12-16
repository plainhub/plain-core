// Adapted from amr-nb 0.2.4 for decoding (see SOURCE.json).
use crate::media::video_coding::amr_nb::basic_op::{Flag, l_shl, round};
const B: [i16; 3] = [7699, -15398, 7699];
const A: [i16; 3] = [8192, 15836, -7667];
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct PostProcessState {
    pub(crate) y2_hi: i16,
    pub(crate) y2_lo: i16,
    pub(crate) y1_hi: i16,
    pub(crate) y1_lo: i16,
    pub(crate) x0: i16,
    pub(crate) x1: i16,
}
impl PostProcessState {
    pub(crate) fn reset(&mut self) {
        *self = Self::default();
    }
}
pub(crate) fn one_word_pairs(
    n: usize,
    u1: i32,
    u2: i32,
    y1: (i16, i16),
    y2: (i16, i16),
) -> ((i16, i16), (i16, i16)) {
    let pair = |u: i32| ((u >> 15) as i16, (u & 0x7fff) as i16);
    match n {
        0 => (y1, y2),
        1 => (pair(u1), y1),
        _ => (pair(u1), pair(u2)),
    }
}
pub(crate) fn post_process(
    st: &mut PostProcessState,
    signal: &mut [i16],
    lg: usize,
    ov: &mut Flag,
) {
    if !post_process_fast(st, &mut signal[..lg], ov) {
        post_process_exact(st, signal, lg, ov);
    }
}
const MAX_LG: usize = 160;
fn post_process_fast(st: &mut PostProcessState, sig: &mut [i16], ov: &mut Flag) -> bool {
    const LIM: i32 = 1 << 28;
    let n = sig.len();
    if n > MAX_LG {
        return false;
    }
    let (c_a1, c_a2) = (A[1] as i64, A[2] as i64);
    let (c_b0, c_b1, c_b2) = (B[0] as i32, B[1] as i32, B[2] as i32);
    let mut u1 = ((st.y1_hi as i32) << 15) + st.y1_lo as i32;
    let mut u2 = ((st.y2_hi as i32) << 15) + st.y2_lo as i32;
    let (mut x1, mut x0) = (st.x1, st.x0);
    let mut ys = [0i32; MAX_LG];
    let mut bad = false;
    for (&v, yo) in sig.iter().zip(&mut ys) {
        let x2 = x1;
        x1 = x0;
        x0 = v;
        let x = (x0 as i32 * c_b0)
            .wrapping_add(x1 as i32 * c_b1)
            .wrapping_add(x2 as i32 * c_b2);
        let rest = (((u2 as i64 * c_a2) >> 15) as i32).wrapping_add(x);
        let y = rest.wrapping_add(((u1 as i64 * c_a1) >> 15) as i32);
        bad |= !(-LIM..LIM).contains(&y);
        *yo = y;
        u2 = u1;
        u1 = y.wrapping_shl(2);
    }
    if bad {
        return false;
    }
    let mut o = false;
    for (s, &y) in sig.iter_mut().zip(&ys) {
        let t = if y >= 1 << 27 {
            i32::MAX
        } else if y < -(1 << 27) {
            i32::MIN
        } else {
            y << 4
        };
        let r = t > i32::MAX - 0x8000;
        o |= r;
        *s = if r {
            i16::MAX
        } else {
            ((t + 0x8000) >> 16) as i16
        };
    }
    *ov |= o;
    (st.x1, st.x0) = (x1, x0);
    ((st.y1_hi, st.y1_lo), (st.y2_hi, st.y2_lo)) =
        one_word_pairs(n, u1, u2, (st.y1_hi, st.y1_lo), (st.y2_hi, st.y2_lo));
    true
}
fn post_process_exact(st: &mut PostProcessState, signal: &mut [i16], lg: usize, ov: &mut Flag) {
    let (c_a1, c_a2) = (A[1] as i64, A[2] as i64);
    let (c_b0, c_b1, c_b2) = (B[0] as i32, B[1] as i32, B[2] as i32);
    let mut u1 = ((st.y1_hi as i32) << 15) + st.y1_lo as i32;
    let mut u2 = ((st.y2_hi as i32) << 15) + st.y2_lo as i32;
    let (mut x1, mut x0) = (st.x1, st.x0);
    for s in &mut signal[..lg] {
        let x2 = x1;
        x1 = x0;
        x0 = *s;
        let x = (x0 as i32 * c_b0)
            .wrapping_add(x1 as i32 * c_b1)
            .wrapping_add(x2 as i32 * c_b2);
        let y = (((u1 as i64 * c_a1) >> 15) as i32).wrapping_add(((u2 as i64 * c_a2) >> 15) as i32);
        let l_tmp = l_shl(y.wrapping_add(x), 3, ov);
        *s = round(l_shl(l_tmp, 1, ov), ov);
        u2 = u1;
        u1 = l_tmp >> 1;
    }
    (st.x1, st.x0) = (x1, x0);
    ((st.y1_hi, st.y1_lo), (st.y2_hi, st.y2_lo)) =
        one_word_pairs(lg, u1, u2, (st.y1_hi, st.y1_lo), (st.y2_hi, st.y2_lo));
}
