// Adapted from amr-nb 0.2.4 for decoding (see SOURCE.json).
use super::{CodecMode, L_SUBFR};
use crate::media::video_coding::amr_nb::basic_op::{Flag, MAX_32, MIN_32, l_shl, round};
use crate::media::video_coding::amr_nb::tables::{
    PH_IMP_LOW, PH_IMP_LOW_MR795, PH_IMP_MID, PH_IMP_MID_MR795,
};
use CodecMode::{MR74, MR102, MR122, MR795};
const PHDGAINMEMSIZE: usize = 5;
const PHDTHR1LTP: i16 = 9830;
const PHDTHR2LTP: i16 = 14746;
const ONFACTPLUS1: i32 = 16384;
const ONLENGTH: i16 = 2;
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct PhDispState {
    pub(crate) gain_mem: [i16; PHDGAINMEMSIZE],
    pub(crate) prev_state: i16,
    pub(crate) prev_cb_gain: i16,
    pub(crate) lock_full: i16,
    pub(crate) onset: i16,
}
impl PhDispState {
    pub(crate) fn reset(&mut self) {
        ph_disp_reset(self);
    }
}
pub(crate) fn ph_disp_reset(state: &mut PhDispState) -> i16 {
    *state = PhDispState::default();
    0
}
pub(crate) fn ph_disp_lock(state: &mut PhDispState) {
    state.lock_full = 1;
}
pub(crate) fn ph_disp_release(state: &mut PhDispState) {
    state.lock_full = 0;
}

pub(crate) fn ph_disp(
    state: &mut PhDispState,
    mode: CodecMode,
    x: &mut [i16],
    cb_gain: i16,
    ltp_gain: i16,
    inno: &mut [i16],
    pitch_fac: i16,
    tmp_shift: i16,
    ov: &mut Flag,
) {
    state.gain_mem[4] = state.gain_mem[3];
    state.gain_mem[3] = state.gain_mem[2];
    state.gain_mem[2] = state.gain_mem[1];
    state.gain_mem[1] = state.gain_mem[0];
    state.gain_mem[0] = ltp_gain;
    let mut imp_nr: i16 = if ltp_gain < PHDTHR2LTP {
        if ltp_gain > PHDTHR1LTP { 1 } else { 0 }
    } else {
        2
    };
    let mut l_temp = (state.prev_cb_gain as i32 * ONFACTPLUS1) << 1;
    if l_temp > 0x1fff_ffff {
        *ov = true;
        l_temp = MAX_32;
    } else if l_temp < -536_870_912 {
        *ov = true;
        l_temp = MIN_32;
    } else {
        l_temp <<= 2;
    }
    let tmp1 = round(l_temp, ov);
    if cb_gain > tmp1 {
        state.onset = ONLENGTH;
    } else if state.onset > 0 {
        state.onset -= 1;
    }
    if state.onset == 0 {
        let i1 = state.gain_mem.iter().filter(|&&g| g < PHDTHR1LTP).count();
        if i1 > 2 {
            imp_nr = 0;
        }
    }
    if imp_nr as i32 > state.prev_state as i32 + 1 && state.onset == 0 {
        imp_nr -= 1;
    }
    if imp_nr < 2 && state.onset > 0 {
        imp_nr += 1;
    }
    if cb_gain < 10 {
        imp_nr = 2;
    }
    if state.lock_full == 1 {
        imp_nr = 0;
    }
    state.prev_state = imp_nr;
    state.prev_cb_gain = cb_gain;
    if mode != MR122 && mode != MR102 && mode != MR74 && imp_nr < 2 {
        let mut inno_sav = [0i16; L_SUBFR];
        let mut ps_poss = [0usize; L_SUBFR];
        let mut nze = 0usize;
        for i in 0..L_SUBFR {
            if inno[i] != 0 {
                ps_poss[nze] = i;
                nze += 1;
            }
            inno_sav[i] = inno[i];
            inno[i] = 0;
        }
        let imp2: &[i16; 2 * L_SUBFR] = if mode == MR795 {
            if imp_nr == 0 {
                &IMP2_LOW_MR795
            } else {
                &IMP2_MID_MR795
            }
        } else if imp_nr == 0 {
            &IMP2_LOW
        } else {
            &IMP2_MID
        };
        let inno: &mut [i16; L_SUBFR] = (&mut inno[..L_SUBFR]).try_into().unwrap();
        let mut o = false;
        for &ppos in &ps_poss[..nze] {
            let w: &[i16; L_SUBFR] = imp2[L_SUBFR - ppos..][..L_SUBFR].try_into().unwrap();
            o |= add_scaled(inno, w, inno_sav[ppos]);
        }
        *ov |= o;
    }
    let x: &mut [i16; L_SUBFR] = (&mut x[..L_SUBFR]).try_into().unwrap();
    total_exc::<false>(
        x,
        inno[..L_SUBFR].try_into().unwrap(),
        pitch_fac,
        cb_gain,
        tmp_shift,
    );
}
#[inline]
pub(crate) fn total_exc<const MAC: bool>(
    x: &mut [i16; L_SUBFR],
    c: &[i16; L_SUBFR],
    pf: i16,
    g: i16,
    shift: i16,
) {
    debug_assert!(shift < 16);
    if pf != i16::MIN && g != i16::MIN && (0..=2).contains(&shift) {
        let k = 1 + shift as u32;
        let (hi, lo) = ((MAX_32 - 0x8000) >> k, i32::MIN >> k);
        for (xi, &ci) in x.iter_mut().zip(c) {
            let t = *xi as i32 * pf as i32 + ci as i32 * g as i32;
            let r = (t.wrapping_shl(k).wrapping_add(0x8000) >> 16) as i16;
            *xi = if t > hi {
                i16::MAX
            } else if t < lo {
                i16::MIN
            } else {
                r
            };
        }
        return;
    }
    for (xi, &ci) in x.iter_mut().zip(c) {
        let p = *xi as i32 * pf as i32;
        let pm = p == 0x4000_0000;
        let a = if pm { MAX_32 } else { p.wrapping_shl(1) };
        let r = ci as i32 * g as i32;
        let rm = r == 0x4000_0000;
        let b = if rm { MAX_32 } else { r << 1 };
        let sum = a.wrapping_add(b);
        let f = ((a ^ sum) & (b ^ sum)) < 0;
        let s = if f { (a >> 31) ^ MAX_32 } else { sum };
        let t = l_shl(s, shift, &mut false);
        let ro = t > MAX_32 - 0x8000;
        *xi = if ro {
            i16::MAX
        } else {
            ((t + 0x8000) >> 16) as i16
        };
    }
}
const fn doubled(imp: &[i16; L_SUBFR]) -> [i16; 2 * L_SUBFR] {
    let mut d = [0i16; 2 * L_SUBFR];
    let mut i = 0;
    while i < 2 * L_SUBFR {
        d[i] = imp[i % L_SUBFR];
        i += 1;
    }
    d
}
const IMP2_LOW: [i16; 2 * L_SUBFR] = doubled(&PH_IMP_LOW);
const IMP2_MID: [i16; 2 * L_SUBFR] = doubled(&PH_IMP_MID);
const IMP2_LOW_MR795: [i16; 2 * L_SUBFR] = doubled(&PH_IMP_LOW_MR795);
const IMP2_MID_MR795: [i16; 2 * L_SUBFR] = doubled(&PH_IMP_MID_MR795);
#[inline(never)]
fn add_scaled(dst: &mut [i16; L_SUBFR], imp: &[i16; L_SUBFR], c: i16) -> bool {
    let mut o = 0u16;
    for (d, &h) in dst.iter_mut().zip(imp) {
        let t = ((c as i32 * h as i32) >> 15) as i16;
        let (s, f) = d.overflowing_add(t);
        o |= f as u16;
        *d = if f {
            if t < 0 { i16::MIN } else { i16::MAX }
        } else {
            s
        };
    }
    o != 0
}
