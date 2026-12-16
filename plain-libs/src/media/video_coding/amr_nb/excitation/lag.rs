// Adapted from amr-nb 0.2.4 for decoding (see SOURCE.json).
use crate::media::video_coding::amr_nb::basic_op::{Flag, mult, sub};

pub(crate) fn dec_lag3(
    index: i16,
    t0_min: i16,
    t0_max: i16,
    i_subfr: i16,
    t0_prev: i16,
    flag4: i16,
    ov: &mut Flag,
) -> (i16, i16) {
    let t0;
    let t0_frac;
    if i_subfr == 0 {
        if index < 197 {
            let mut tmp_lag = index.wrapping_add(2);
            tmp_lag = mult(tmp_lag, 10923, ov);
            let mut i = tmp_lag.wrapping_add(19);
            t0 = i;
            i <<= 1;
            i = i.wrapping_add(t0);
            tmp_lag = index.wrapping_sub(i);
            t0_frac = tmp_lag.wrapping_add(58);
        } else {
            t0 = index.wrapping_sub(112);
            t0_frac = 0;
        }
    } else if flag4 == 0 {
        let mut i = index.wrapping_add(2);
        i = ((i as i32 * 10923) >> 15) as i16;
        i = i.wrapping_sub(1);
        t0 = i.wrapping_add(t0_min);
        i = i.wrapping_add(i << 1);
        let tmp_lag = index.wrapping_sub(2);
        t0_frac = tmp_lag.wrapping_sub(i);
    } else {
        let mut tmp_lag = t0_prev;
        let mut i = sub(tmp_lag, t0_min, ov);
        if i > 5 {
            tmp_lag = t0_min.wrapping_add(5);
        }
        i = t0_max.wrapping_sub(tmp_lag);
        if i > 4 {
            tmp_lag = t0_max.wrapping_sub(4);
        }
        if index < 4 {
            i = tmp_lag.wrapping_sub(5);
            t0 = i.wrapping_add(index);
            t0_frac = 0;
        } else if index < 12 {
            i = index.wrapping_sub(5);
            i = ((i as i32 * 10923) >> 15) as i16;
            i = i.wrapping_sub(1);
            t0 = i.wrapping_add(tmp_lag);
            i = i.wrapping_add(i << 1);
            tmp_lag = index.wrapping_sub(9);
            t0_frac = tmp_lag.wrapping_sub(i);
        } else {
            i = index.wrapping_sub(12);
            i = i.wrapping_add(tmp_lag);
            t0 = i.wrapping_add(1);
            t0_frac = 0;
        }
    }
    (t0, t0_frac)
}
pub(crate) fn dec_lag6(
    index: i16,
    pit_min: i16,
    pit_max: i16,
    i_subfr: i16,
    t0: &mut i16,
    _ov: &mut Flag,
) -> i16 {
    if i_subfr == 0 {
        if index < 463 {
            let mut i = index.wrapping_add(5);
            i = ((i as i32 * 5462) >> 15) as i16;
            i = i.wrapping_add(17);
            *t0 = i;
            i <<= 1;
            i = i.wrapping_add(*t0);
            i <<= 1;
            i = index.wrapping_sub(i);
            i.wrapping_add(105)
        } else {
            *t0 = index.wrapping_sub(368);
            0
        }
    } else {
        let mut t0_min = t0.wrapping_sub(5);
        if t0_min < pit_min {
            t0_min = pit_min;
        }
        let mut t0_max = t0_min.wrapping_add(9);
        if t0_max > pit_max {
            t0_max = pit_max;
            t0_min = t0_max.wrapping_sub(9);
        }
        let mut i = index.wrapping_add(5);
        i = ((i as i32 * 5462) >> 15) as i16;
        i = i.wrapping_sub(1);
        *t0 = i.wrapping_add(t0_min);
        i = i.wrapping_add(i << 1);
        i <<= 1;
        let k = index.wrapping_sub(3);
        k.wrapping_sub(i)
    }
}
