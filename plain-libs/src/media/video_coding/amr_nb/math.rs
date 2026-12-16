// Adapted from amr-nb 0.2.4 for decoding (see SOURCE.json).
use crate::media::video_coding::amr_nb::basic_op::{Flag, l_msu, l_mult, l_shl, l_shr_r, norm_l};
use crate::media::video_coding::amr_nb::tables::{INV_SQRT_TBL, LOG2_TBL, POW2_TBL, SQRT_L_TBL};
pub(crate) fn inv_sqrt(l_x: i32, _ov: &mut Flag) -> i32 {
    if l_x <= 0 {
        return 0x3fff_ffff;
    }
    let mut exp = norm_l(l_x);
    let mut x = l_x << exp;
    exp = 30 - exp;
    if exp & 1 == 0 {
        x >>= 1;
    }
    exp >>= 1;
    exp += 1;
    x >>= 9;
    let i = (x >> 16) as i16 - 16;
    let a = ((x >> 1) as i16) & 0x7fff;
    let i = i as usize;
    let mut y = (INV_SQRT_TBL[i] as i32) << 16;
    let tmp = INV_SQRT_TBL[i].wrapping_sub(INV_SQRT_TBL[i + 1]);
    y = y.wrapping_sub((tmp as i32 * a as i32) << 1);
    y >> exp
}
pub(crate) fn log2_norm(l_x: i32, exp: i16) -> (i16, i16) {
    if l_x <= 0 {
        return (0, 0);
    }
    let exponent = 30 - exp;
    let x = l_x >> 10;
    let i = ((x >> 15) as i16 - 32) as usize;
    let a = x & 0x7fff;
    let mut y = (LOG2_TBL[i] as i32) << 16;
    let tmp = LOG2_TBL[i].wrapping_sub(LOG2_TBL[i + 1]);
    y = y.wrapping_sub((tmp as i32 * a) << 1);
    (exponent, (y >> 16) as i16)
}
pub(crate) fn log2(l_x: i32, _ov: &mut Flag) -> (i16, i16) {
    let exp = norm_l(l_x);
    log2_norm(l_x.wrapping_shl(exp as u32), exp)
}
pub(crate) fn pow2(exponent: i16, fraction: i16, ov: &mut Flag) -> i32 {
    let mut x = l_mult(fraction, 32, ov);
    let i = (((x >> 16) as i16) & 31) as usize;
    let a = ((x >> 1) & 0x7fff) as i16;
    x = (POW2_TBL[i] as i32) << 16;
    let tmp = POW2_TBL[i].wrapping_sub(POW2_TBL[i + 1]);
    x = l_msu(x, tmp, a, ov);
    l_shr_r(x, 30i16.wrapping_sub(exponent), ov)
}
pub(crate) fn sqrt_l_exp(l_x: i32, ov: &mut Flag) -> (i32, i16) {
    if l_x <= 0 {
        return (0, 0);
    }
    let e = norm_l(l_x) & !1;
    let mut x = l_shl(l_x, e, ov);
    x >>= 10;
    let mut i = ((x >> 15) as i16) & 63;
    let a = (x as i16) & 0x7fff;
    if i > 15 {
        i -= 16;
    }
    let i = i as usize;
    let mut y = (SQRT_L_TBL[i] as i32) << 16;
    let tmp = SQRT_L_TBL[i].wrapping_sub(SQRT_L_TBL[i + 1]);
    y = l_msu(y, tmp, a, ov);
    (y, e)
}
