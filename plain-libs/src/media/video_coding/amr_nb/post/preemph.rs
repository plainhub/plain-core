// Adapted from amr-nb 0.2.4 for decoding (see SOURCE.json).
use super::L_FRAME;
use crate::media::video_coding::amr_nb::basic_op::{Flag, MAX_16, MIN_16};
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct PreemphasisState {
    pub(crate) mem_pre: i16,
}
impl PreemphasisState {
    pub(crate) fn reset(&mut self) {
        self.mem_pre = 0;
    }
}
pub(crate) fn preemphasis(
    st: &mut PreemphasisState,
    signal: &mut [i16],
    g: i16,
    l: usize,
    ov: &mut Flag,
) {
    let x = &mut signal[..l];
    debug_assert!((1..=L_FRAME).contains(&l));
    let mut prev = [0i16; L_FRAME];
    prev[0] = st.mem_pre;
    prev[1..l].copy_from_slice(&x[..l - 1]);
    st.mem_pre = x[l - 1];
    let mut sat = 0u32;
    for (o, &p) in x.iter_mut().zip(&prev[..l]) {
        let m0 = (g as i32 * p as i32) >> 15; // mult: > MAX_16 only for (-32768)^2
        let m = m0.min(0x7fff);
        let d = *o as i32 - m;
        let r = d.clamp(MIN_16 as i32, MAX_16 as i32);
        sat |= (m0 != m) as u32 | (r != d) as u32;
        *o = r as i16;
    }
    *ov |= sat != 0;
}
