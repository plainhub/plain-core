// Adapted from amr-nb 0.2.4 for decoding (see SOURCE.json).
use super::L_SUBFR;
use crate::media::video_coding::amr_nb::basic_op::{Flag, add, l_mult, l_shr, mult, negate, shl};
use crate::media::video_coding::amr_nb::tables::{DGRAY, STARTPOS};
fn place_pulses(pos: &[i16], mut sign: i16, cod: &mut [i16]) {
    for p in pos {
        let i = sign & 1;
        cod[*p as usize] = i.wrapping_mul(16383).wrapping_sub(8192);
        sign >>= 1;
    }
}
pub(crate) fn decode_2i40_9bits(
    sub_nr: i16,
    sign: i16,
    mut index: i16,
    cod: &mut [i16],
    ov: &mut Flag,
) {
    let mut pos = [0i16; 2];
    let mut j = index & 64;
    j >>= 3;
    let mut i = index & 7;
    let mut k = shl(sub_nr, 1, ov);
    k = k.wrapping_add(j);
    pos[0] = i.wrapping_mul(5).wrapping_add(STARTPOS[k as usize]);
    k += 1;
    index >>= 3;
    i = index & 7;
    pos[1] = i.wrapping_mul(5).wrapping_add(STARTPOS[k as usize]);
    cod[..L_SUBFR].fill(0);
    place_pulses(&pos, sign, cod);
}
pub(crate) fn decode_2i40_11bits(sign: i16, mut index: i16, cod: &mut [i16]) {
    let mut pos = [0i16; 2];
    let mut j = index & 1;
    index >>= 1;
    let mut i = index & 7;
    pos[0] = i * 5 + j * 2 + 1;
    index >>= 3;
    j = index & 3;
    index >>= 2;
    i = index & 7;
    pos[1] = if j == 3 { i * 5 + 4 } else { i * 5 + j };
    cod[..L_SUBFR].fill(0);
    place_pulses(&pos, sign, cod);
}
pub(crate) fn decode_3i40_14bits(sign: i16, mut index: i16, cod: &mut [i16]) {
    let mut pos = [0i16; 3];
    let mut i = index & 7;
    pos[0] = i * 5;
    index >>= 3;
    let mut j = index & 1;
    index >>= 1;
    i = index & 7;
    pos[1] = i * 5 + j * 2 + 1;
    index >>= 3;
    j = index & 1;
    index >>= 1;
    i = index & 7;
    pos[2] = i * 5 + j * 2 + 2;
    cod[..L_SUBFR].fill(0);
    place_pulses(&pos, sign, cod);
}
pub(crate) fn decode_4i40_17bits(sign: i16, mut index: i16, cod: &mut [i16]) {
    let mut pos = [0i16; 4];
    let mut i = DGRAY[(index & 7) as usize];
    pos[0] = i * 5;
    index >>= 3;
    i = DGRAY[(index & 7) as usize];
    pos[1] = i * 5 + 1;
    index >>= 3;
    i = DGRAY[(index & 7) as usize];
    pos[2] = i * 5 + 2;
    index >>= 3;
    let j = index & 1;
    index >>= 1;
    i = DGRAY[(index & 7) as usize];
    pos[3] = i * 5 + 3 + j;
    cod[..L_SUBFR].fill(0);
    place_pulses(&pos, sign, cod);
}
fn decompress10(
    mut msbs: i16,
    lsbs: i16,
    index1: usize,
    index2: usize,
    index3: usize,
    pos_indx: &mut [i16],
    ov: &mut Flag,
) {
    if msbs > 124 {
        msbs = 124;
    }
    let mut ia = mult(msbs, 1311, ov);
    let mut t = l_mult(ia, 25, ov);
    ia = (msbs as i32).wrapping_sub(t >> 1) as i16;
    let mut ib = mult(ia, 6554, ov);
    t = l_mult(ib, 5, ov);
    ib = ia.wrapping_sub((t >> 1) as i16);
    ib = shl(ib, 1, ov);
    let mut ic = lsbs.wrapping_sub((lsbs >> 2) << 2);
    pos_indx[index1] = ib.wrapping_add(ic & 1);
    ib = mult(ia, 6554, ov);
    ib = shl(ib, 1, ov);
    pos_indx[index2] = ib.wrapping_add(ic >> 1);
    ib = lsbs >> 2;
    ic = mult(msbs, 1311, ov);
    ic = shl(ic, 1, ov);
    pos_indx[index3] = add(ib, ic, ov);
}
const NB_TRACK_MR102: usize = 4;
fn decompress_code(indx: &[i16], sign_indx: &mut [i16], pos_indx: &mut [i16], ov: &mut Flag) {
    sign_indx[..NB_TRACK_MR102].copy_from_slice(&indx[..NB_TRACK_MR102]);
    let mut msbs = indx[NB_TRACK_MR102] >> 3;
    let mut lsbs = indx[NB_TRACK_MR102] & 7;
    decompress10(msbs, lsbs, 0, 4, 1, pos_indx, ov);
    msbs = indx[NB_TRACK_MR102 + 1] >> 3;
    lsbs = indx[NB_TRACK_MR102 + 1] & 7;
    decompress10(msbs, lsbs, 2, 6, 5, pos_indx, ov);
    msbs = indx[NB_TRACK_MR102 + 2] >> 2;
    lsbs = indx[NB_TRACK_MR102 + 2] & 3;
    let mut t = l_mult(msbs, 25, ov);
    let mut ia = l_shr(t, 1, ov) as i16;
    ia = ia.wrapping_add(12);
    let msbs0_24 = ia >> 5;
    ia = mult(msbs0_24, 6554, ov);
    ia &= 1;
    let mut ib = mult(msbs0_24, 6554, ov);
    t = l_mult(ib, 5, ov);
    ib = msbs0_24.wrapping_sub((t >> 1) as i16);
    if ia == 1 {
        ib = 4i16.wrapping_sub(ib);
    }
    ib = shl(ib, 1, ov);
    ia = lsbs & 1;
    pos_indx[3] = add(ib, ia, ov);
    ia = mult(msbs0_24, 6554, ov);
    ia = shl(ia, 1, ov);
    pos_indx[7] = ia.wrapping_add(lsbs >> 1);
}
pub(crate) fn dec_8i40_31bits(index: &[i16], cod: &mut [i16], ov: &mut Flag) {
    const POS_CODE: i16 = 8191;
    const NEG_CODE: i16 = 8191;
    let mut linear_signs = [0i16; NB_TRACK_MR102];
    let mut linear_codewords = [0i16; 8];
    cod[..L_SUBFR].fill(0);
    decompress_code(index, &mut linear_signs, &mut linear_codewords, ov);
    for j in 0..NB_TRACK_MR102 {
        let pos1 = (linear_codewords[j] << 2).wrapping_add(j as i16);
        let mut sign = if linear_signs[j] == 0 {
            POS_CODE
        } else {
            -NEG_CODE
        };
        if pos1 < L_SUBFR as i16 {
            cod[pos1 as usize] = sign;
        }
        let pos2 = (linear_codewords[j + 4] << 2).wrapping_add(j as i16);
        if pos2 < pos1 {
            sign = negate(sign);
        }
        if pos2 < L_SUBFR as i16 {
            cod[pos2 as usize] = cod[pos2 as usize].wrapping_add(sign);
        }
    }
}
pub(crate) fn dec_10i40_35bits(index: &[i16], cod: &mut [i16]) {
    const NB_TRACK: usize = 5;
    cod[..L_SUBFR].fill(0);
    for j in 0..NB_TRACK {
        let tmp = index[j];
        let mut i = DGRAY[(tmp & 7) as usize];
        i = i.wrapping_mul(5);
        let pos1 = i.wrapping_add(j as i16);
        i = (tmp >> 3) & 1;
        let mut sign: i16 = if i == 0 { 4096 } else { -4096 };
        cod[pos1 as usize] = sign;
        i = DGRAY[(index[j + 5] & 7) as usize];
        i = i.wrapping_mul(5);
        let pos2 = i.wrapping_add(j as i16);
        if pos2 < pos1 {
            sign = negate(sign);
        }
        cod[pos2 as usize] = cod[pos2 as usize].wrapping_add(sign);
    }
}
