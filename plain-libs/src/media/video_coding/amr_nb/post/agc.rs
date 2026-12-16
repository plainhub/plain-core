// Adapted from amr-nb 0.2.4 for decoding (see SOURCE.json).
use crate::media::video_coding::amr_nb::basic_op::{
    Flag, MAX_16, MAX_32, MIN_16, MIN_32, add, div_s, l_mac_energy, l_mult, l_shl, l_shr, mult,
    norm_l, round, sub,
};
use crate::media::video_coding::amr_nb::cnst::L_FRAME;
use crate::media::video_coding::amr_nb::math::inv_sqrt;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct AgcState {
    pub(crate) past_gain: i16,
}
impl Default for AgcState {
    fn default() -> Self {
        Self { past_gain: 4096 }
    }
}
impl AgcState {
    pub(crate) fn reset(&mut self) {
        self.past_gain = 4096;
    }
}
fn energy_old(in_: &[i16], l_trm: usize, ov: &mut Flag) -> i32 {
    let mut t = [0i16; L_FRAME];
    for (t, &v) in t.iter_mut().zip(&in_[..l_trm]) {
        *t = v >> 2;
    }
    l_mac_energy(&t[..l_trm], ov)
}
fn energy_new(in_: &[i16], l_trm: usize, ov: &mut Flag) -> i32 {
    let ov_save = *ov;
    let s = l_mac_energy(&in_[..l_trm], ov);
    if s != MAX_32 {
        s >> 4
    } else {
        *ov = ov_save;
        energy_old(in_, l_trm, ov)
    }
}
pub(crate) fn agc(
    st: &mut AgcState,
    sig_in: &[i16],
    sig_out: &mut [i16],
    agc_fac: i16,
    l_trm: usize,
    ov: &mut Flag,
) {
    let mut s = energy_new(sig_out, l_trm, ov);
    if s == 0 {
        st.past_gain = 0;
        return;
    }
    let mut exp = norm_l(s) - 1;
    let mut l_temp = l_shl(s, exp, ov);
    let gain_out = round(l_temp, ov);
    s = energy_new(sig_in, l_trm, ov);
    let g0: i16 = if s == 0 {
        0
    } else {
        let i = norm_l(s);
        l_temp = l_shl(s, i, ov);
        let gain_in = round(l_temp, ov);
        exp -= i;
        s = div_s(gain_out, gain_in) as i32;
        s = l_shl(s, 7, ov);
        s = l_shr(s, exp, ov);
        s = inv_sqrt(s, ov);
        let i = round(l_shl(s, 9, ov), ov);
        mult(i, sub(32767, agc_fac, ov), ov)
    };
    let mut gain = st.past_gain;
    if agc_fac >= 0 && g0 >= 0 {
        let mut gains = [0i16; L_FRAME];
        let mut sat = false;
        for g in &mut gains[..l_trm] {
            let s = ((gain as i32 * agc_fac as i32) >> 15) + g0 as i32;
            sat |= s > MAX_16 as i32;
            gain = s.min(MAX_16 as i32) as i16;
            *g = gain;
        }
        *ov |= sat;
        for (v, &g) in sig_out[..l_trm].iter_mut().zip(&gains) {
            let p = *v as i32 * g as i32;
            *v = (p.clamp(-(1 << 27), (1 << 27) - 1) >> 12) as i16;
        }
    } else {
        for v in &mut sig_out[..l_trm] {
            gain = mult(gain, agc_fac, ov);
            gain = add(gain, g0, ov);
            *v = (l_shl(l_mult(*v, gain, ov), 3, ov) >> 16) as i16;
        }
    }
    st.past_gain = gain;
}
pub(crate) fn agc2(sig_in: &[i16], sig_out: &mut [i16], l_trm: usize, ov: &mut Flag) {
    let mut s = energy_new(sig_out, l_trm, ov);
    if s == 0 {
        return;
    }
    let mut exp = norm_l(s) - 1;
    let mut l_temp = l_shl(s, exp, ov);
    let gain_out = round(l_temp, ov);
    s = energy_new(sig_in, l_trm, ov);
    let g0 = if s == 0 {
        0
    } else {
        let i = norm_l(s);
        l_temp = l_shl(s, i, ov);
        let gain_in = round(l_temp, ov);
        exp -= i;
        let temp = div_s(gain_out, gain_in);
        s = temp as i32;
        s = if s > 0x00FF_FFFF {
            MAX_32
        } else if s < -16_777_216 {
            MIN_32
        } else {
            s << 7
        };
        s = l_shr(s, exp, ov);
        s = inv_sqrt(s, ov);
        l_temp = if s > 0x003F_FFFF {
            MAX_32
        } else if s < -4_194_304 {
            MIN_32
        } else {
            s << 9
        };
        round(l_temp, ov)
    };
    for i in (0..l_trm).rev() {
        let l_temp = l_mult(sig_out[i], g0, ov);
        sig_out[i] = if l_temp > 0x0FFF_FFFF {
            MAX_16
        } else if l_temp < -268_435_456 {
            MIN_16
        } else {
            (l_temp >> 13) as i16
        };
    }
}
