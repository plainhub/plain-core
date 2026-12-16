// Adapted from amr-nb 0.2.4 for decoding (see SOURCE.json).
use super::agc::{AgcState, agc};
use super::filt::{residu, syn_filt, weight_ai};
use super::preemph::{PreemphasisState, preemphasis};
use super::{AGC_FAC, CodecMode, L_FRAME, L_SUBFR, M, MP1, MU};
use crate::media::video_coding::amr_nb::basic_op::{Flag, MAX_32, div_s, l_mac, l_mult};
const L_H: usize = 22;
const GAMMA3_MR122: [i16; M] = [22938, 16057, 11240, 7868, 5508, 3856, 2699, 1889, 1322, 925];
const GAMMA3: [i16; M] = [18022, 9912, 5451, 2998, 1649, 907, 499, 274, 151, 83];
const GAMMA4_MR122: [i16; M] = [
    24576, 18432, 13824, 10368, 7776, 5832, 4374, 3281, 2461, 1846,
];
const GAMMA4: [i16; M] = [22938, 16057, 11240, 7868, 5508, 3856, 2699, 1889, 1322, 925];
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct PostFilterState {
    pub(crate) res2: [i16; L_SUBFR],
    pub(crate) mem_syn_pst: [i16; M],
    pub(crate) preemph_state: PreemphasisState,
    pub(crate) agc_state: AgcState,
    pub(crate) synth_buf: [i16; M + L_FRAME],
}
impl Default for PostFilterState {
    fn default() -> Self {
        Self {
            res2: [0; L_SUBFR],
            mem_syn_pst: [0; M],
            preemph_state: PreemphasisState::default(),
            agc_state: AgcState::default(),
            synth_buf: [0; M + L_FRAME],
        }
    }
}
impl PostFilterState {
    pub(crate) fn reset(&mut self) {
        self.mem_syn_pst = [0; M];
        self.res2 = [0; L_SUBFR];
        self.synth_buf = [0; M + L_FRAME];
        self.agc_state.reset();
        self.preemph_state.reset();
    }
}
fn autocorr_h(h: &[i16; L_H], lag: usize, ov: &mut Flag) -> i32 {
    let (sum, abs) = h[..L_H - lag]
        .iter()
        .zip(&h[lag..])
        .fold((0i32, 0i64), |(s, a), (&x, &y)| {
            let p = x as i32 * y as i32;
            (s.wrapping_add(p << 1), a + (p.unsigned_abs() as i64))
        });
    if 2 * abs <= MAX_32 as i64 {
        return sum;
    }
    autocorr_h_chain(h, lag, ov)
}
#[cold]
fn autocorr_h_chain(h: &[i16; L_H], lag: usize, ov: &mut Flag) -> i32 {
    let mut l_tmp = l_mult(h[0], h[lag], ov);
    for i in 1..L_H - lag {
        l_tmp = l_mac(l_tmp, h[i], h[i + lag], ov);
    }
    l_tmp
}
pub(crate) fn post_filter(
    st: &mut PostFilterState,
    mode: CodecMode,
    syn: &mut [i16],
    az_4: &[i16],
    ov: &mut Flag,
) {
    let mut ap3 = [0i16; MP1];
    let mut ap4 = [0i16; MP1];
    st.synth_buf[M..M + L_FRAME].copy_from_slice(&syn[..L_FRAME]);
    for (sf, i_subfr) in (0..L_FRAME).step_by(L_SUBFR).enumerate() {
        let az = &az_4[sf * MP1..(sf + 1) * MP1];
        if mode == CodecMode::MR122 || mode == CodecMode::MR102 {
            weight_ai(az, &GAMMA3_MR122, &mut ap3);
            weight_ai(az, &GAMMA4_MR122, &mut ap4);
        } else {
            weight_ai(az, &GAMMA3, &mut ap3);
            weight_ai(az, &GAMMA4, &mut ap4);
        }
        residu(&ap3, &st.synth_buf[i_subfr..], &mut st.res2, L_SUBFR);
        let mut x = [0i16; L_H.next_multiple_of(8)];
        x[..MP1].copy_from_slice(&ap3);
        let mut mem = [0i16; M]; // the C's &h[M + 1..]: zeros
        let mut hp = [0i16; L_H.next_multiple_of(8)];
        syn_filt(&ap4, &x, &mut hp, x.len(), &mut mem, false);
        let h: [i16; L_H] = hp[..L_H].try_into().unwrap();
        let temp1 = (autocorr_h(&h, 0, ov) >> 16) as i16;
        let mut temp2 = (autocorr_h(&h, 1, ov) >> 16) as i16;
        if temp2 <= 0 {
            temp2 = 0;
        } else {
            let mut l_tmp = (temp2 as i32 * MU as i32) >> 15;
            if l_tmp & 0x0001_0000 != 0 {
                l_tmp |= 0xffff_0000u32 as i32;
            }
            temp2 = l_tmp as i16;
            temp2 = div_s(temp2, temp1);
        }
        preemphasis(&mut st.preemph_state, &mut st.res2, temp2, L_SUBFR, ov);
        syn_filt(
            &ap4,
            &st.res2,
            &mut syn[i_subfr..i_subfr + L_SUBFR],
            L_SUBFR,
            &mut st.mem_syn_pst,
            true,
        );
        agc(
            &mut st.agc_state,
            &st.synth_buf[M + i_subfr..M + i_subfr + L_SUBFR],
            &mut syn[i_subfr..i_subfr + L_SUBFR],
            AGC_FAC,
            L_SUBFR,
            ov,
        );
    }
    st.synth_buf.copy_within(L_FRAME..L_FRAME + M, 0);
}
