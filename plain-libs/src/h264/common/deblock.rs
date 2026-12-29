# [rustfmt :: skip] const ALPHA : [i32 ; 52] = [0 , 0 , 0 , 0 , 0 , 0 , 0 , 0 , 0 , 0 , 0 , 0 , 0 , 0 , 0 , 0 , 4 , 4 , 5 , 6 , 7 , 8 , 9 , 10 , 12 , 13 , 15 , 17 , 20 , 22 , 25 , 28 , 32 , 36 , 40 , 45 , 50 , 56 , 63 , 71 , 80 , 90 , 101 , 113 , 127 , 144 , 162 , 182 , 203 , 226 , 255 , 255 ,] ;
# [rustfmt :: skip] const BETA : [i32 ; 52] = [0 , 0 , 0 , 0 , 0 , 0 , 0 , 0 , 0 , 0 , 0 , 0 , 0 , 0 , 0 , 0 , 2 , 2 , 2 , 3 , 3 , 3 , 3 , 4 , 4 , 4 , 6 , 6 , 7 , 7 , 8 , 8 , 9 , 9 , 10 , 10 , 11 , 11 , 12 , 12 , 13 , 13 , 14 , 14 , 15 , 15 , 16 , 16 , 17 , 17 , 18 , 18 ,] ;
# [rustfmt :: skip] const TC0 : [[i32 ; 3] ; 52] = [[0 , 0 , 0] , [0 , 0 , 0] , [0 , 0 , 0] , [0 , 0 , 0] , [0 , 0 , 0] , [0 , 0 , 0] , [0 , 0 , 0] , [0 , 0 , 0] , [0 , 0 , 0] , [0 , 0 , 0] , [0 , 0 , 0] , [0 , 0 , 0] , [0 , 0 , 0] , [0 , 0 , 0] , [0 , 0 , 0] , [0 , 0 , 0] , [0 , 0 , 0] , [0 , 0 , 1] , [0 , 0 , 1] , [0 , 0 , 1] , [0 , 0 , 1] , [0 , 1 , 1] , [0 , 1 , 1] , [1 , 1 , 1] , [1 , 1 , 1] , [1 , 1 , 1] , [1 , 1 , 1] , [1 , 1 , 2] , [1 , 1 , 2] , [1 , 1 , 2] , [1 , 1 , 2] , [1 , 2 , 3] , [1 , 2 , 3] , [2 , 2 , 3] , [2 , 2 , 4] , [2 , 3 , 4] , [2 , 3 , 4] , [3 , 3 , 5] , [3 , 4 , 6] , [3 , 4 , 6] , [4 , 5 , 7] , [4 , 5 , 8] , [4 , 6 , 9] , [5 , 7 , 10] , [6 , 8 , 11] , [6 , 8 , 13] , [7 , 10 , 14] , [8 , 11 , 16] , [9 , 12 , 18] , [10 , 13 , 20] , [11 , 15 , 23] , [13 , 17 , 25] ,] ;
#[inline]
fn clip1(v: i32) -> u8 {
    v.clamp(0, 255) as u8
}
#[inline]
fn clip3(lo: i32, hi: i32, v: i32) -> i32 {
    v.clamp(lo, hi)
}
struct Line {
    base: usize,
    step: isize,
}
fn filter_luma_line(plane: &mut [u8], line: &Line, bs: i32, alpha: i32, beta: i32, tc0: i32) {
    let at = |i: isize| -> i32 { plane[(line.base as isize + i * line.step) as usize] as i32 };
    let (p0, p1, p2, p3) = (at(-1), at(-2), at(-3), at(-4));
    let (q0, q1, q2, q3) = (at(0), at(1), at(2), at(3));
    if (p0 - q0).abs() >= alpha || (p1 - p0).abs() >= beta || (q1 - q0).abs() >= beta {
        return;
    }
    let set = |plane: &mut [u8], i: isize, v: u8| {
        plane[(line.base as isize + i * line.step) as usize] = v;
    };
    let ap = (p2 - p0).abs();
    let aq = (q2 - q0).abs();
    if bs < 4 {
        let tc = tc0 + (ap < beta) as i32 + (aq < beta) as i32;
        let delta = clip3(-tc, tc, (((q0 - p0) << 2) + (p1 - q1) + 4) >> 3);
        set(plane, -1, clip1(p0 + delta));
        set(plane, 0, clip1(q0 - delta));
        if ap < beta {
            let d = clip3(-tc0, tc0, (p2 + ((p0 + q0 + 1) >> 1) - (p1 << 1)) >> 1);
            set(plane, -2, clip1(p1 + d));
        }
        if aq < beta {
            let d = clip3(-tc0, tc0, (q2 + ((p0 + q0 + 1) >> 1) - (q1 << 1)) >> 1);
            set(plane, 1, clip1(q1 + d));
        }
    } else {
        let strong = (p0 - q0).abs() < (alpha >> 2) + 2;
        if strong && ap < beta {
            set(
                plane,
                -1,
                clip1((p2 + 2 * p1 + 2 * p0 + 2 * q0 + q1 + 4) >> 3),
            );
            set(plane, -2, clip1((p2 + p1 + p0 + q0 + 2) >> 2));
            set(plane, -3, clip1((2 * p3 + 3 * p2 + p1 + p0 + q0 + 4) >> 3));
        } else {
            set(plane, -1, clip1((2 * p1 + p0 + q1 + 2) >> 2));
        }
        if strong && aq < beta {
            set(
                plane,
                0,
                clip1((q2 + 2 * q1 + 2 * q0 + 2 * p0 + p1 + 4) >> 3),
            );
            set(plane, 1, clip1((q2 + q1 + q0 + p0 + 2) >> 2));
            set(plane, 2, clip1((2 * q3 + 3 * q2 + q1 + q0 + p0 + 4) >> 3));
        } else {
            set(plane, 0, clip1((2 * q1 + q0 + p1 + 2) >> 2));
        }
    }
}
fn filter_luma_line_contig(
    plane: &mut [u8],
    base: usize,
    bs: i32,
    alpha: i32,
    beta: i32,
    tc0: i32,
) {
    let w = &mut plane[base - 4..][..8];
    let (p0, p1, p2, p3) = (w[3] as i32, w[2] as i32, w[1] as i32, w[0] as i32);
    let (q0, q1, q2, q3) = (w[4] as i32, w[5] as i32, w[6] as i32, w[7] as i32);
    if (p0 - q0).abs() >= alpha || (p1 - p0).abs() >= beta || (q1 - q0).abs() >= beta {
        return;
    }
    let ap = (p2 - p0).abs();
    let aq = (q2 - q0).abs();
    if bs < 4 {
        let tc = tc0 + (ap < beta) as i32 + (aq < beta) as i32;
        let delta = clip3(-tc, tc, (((q0 - p0) << 2) + (p1 - q1) + 4) >> 3);
        w[3] = clip1(p0 + delta);
        w[4] = clip1(q0 - delta);
        if ap < beta {
            let d = clip3(-tc0, tc0, (p2 + ((p0 + q0 + 1) >> 1) - (p1 << 1)) >> 1);
            w[2] = clip1(p1 + d);
        }
        if aq < beta {
            let d = clip3(-tc0, tc0, (q2 + ((p0 + q0 + 1) >> 1) - (q1 << 1)) >> 1);
            w[5] = clip1(q1 + d);
        }
    } else {
        let strong = (p0 - q0).abs() < (alpha >> 2) + 2;
        if strong && ap < beta {
            w[3] = clip1((p2 + 2 * p1 + 2 * p0 + 2 * q0 + q1 + 4) >> 3);
            w[2] = clip1((p2 + p1 + p0 + q0 + 2) >> 2);
            w[1] = clip1((2 * p3 + 3 * p2 + p1 + p0 + q0 + 4) >> 3);
        } else {
            w[3] = clip1((2 * p1 + p0 + q1 + 2) >> 2);
        }
        if strong && aq < beta {
            w[4] = clip1((q2 + 2 * q1 + 2 * q0 + 2 * p0 + p1 + 4) >> 3);
            w[5] = clip1((q2 + q1 + q0 + p0 + 2) >> 2);
            w[6] = clip1((2 * q3 + 3 * q2 + q1 + q0 + p0 + 4) >> 3);
        } else {
            w[4] = clip1((2 * q1 + q0 + p1 + 2) >> 2);
        }
    }
}
fn filter_chroma_line_contig(
    plane: &mut [u8],
    base: usize,
    bs: i32,
    alpha: i32,
    beta: i32,
    tc0: i32,
) {
    let w = &mut plane[base - 2..][..4];
    let (p0, p1) = (w[1] as i32, w[0] as i32);
    let (q0, q1) = (w[2] as i32, w[3] as i32);
    if (p0 - q0).abs() >= alpha || (p1 - p0).abs() >= beta || (q1 - q0).abs() >= beta {
        return;
    }
    if bs < 4 {
        let tc = tc0 + 1;
        let delta = clip3(-tc, tc, (((q0 - p0) << 2) + (p1 - q1) + 4) >> 3);
        w[1] = clip1(p0 + delta);
        w[2] = clip1(q0 - delta);
    } else {
        w[1] = clip1((2 * p1 + p0 + q1 + 2) >> 2);
        w[2] = clip1((2 * q1 + q0 + p1 + 2) >> 2);
    }
}
fn filter_chroma_line(plane: &mut [u8], line: &Line, bs: i32, alpha: i32, beta: i32, tc0: i32) {
    let at = |i: isize| -> i32 { plane[(line.base as isize + i * line.step) as usize] as i32 };
    let (p0, p1) = (at(-1), at(-2));
    let (q0, q1) = (at(0), at(1));
    if (p0 - q0).abs() >= alpha || (p1 - p0).abs() >= beta || (q1 - q0).abs() >= beta {
        return;
    }
    let set = |plane: &mut [u8], i: isize, v: u8| {
        plane[(line.base as isize + i * line.step) as usize] = v;
    };
    if bs < 4 {
        let tc = tc0 + 1;
        let delta = clip3(-tc, tc, (((q0 - p0) << 2) + (p1 - q1) + 4) >> 3);
        set(plane, -1, clip1(p0 + delta));
        set(plane, 0, clip1(q0 - delta));
    } else {
        set(plane, -1, clip1((2 * p1 + p0 + q1 + 2) >> 2));
        set(plane, 0, clip1((2 * q1 + q0 + p1 + 2) >> 2));
    }
}
pub struct BlockInfo<'a> {
    pub inter: &'a [bool],
    pub nnz: &'a [u8],
    pub mv: &'a [(i32, i32)],
    pub ref_id: &'a [i32],
    pub mv1: &'a [(i32, i32)],
    pub ref_id1: &'a [i32],
    pub w4: usize,
    pub poc0: &'a [i32],
    pub poc1: &'a [i32],
}
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub struct MbBs {
    pub v: [[u8; 4]; 4],
    pub h: [[u8; 4]; 4],
}
const NO_REF: i32 = i32::MIN;
#[inline]
pub fn intra_mb_bs(mb_x: usize, mb_y: usize) -> MbBs {
    const fn intra_bs(left: bool, top: bool) -> MbBs {
        MbBs {
            v: [if left { [4; 4] } else { [0; 4] }, [3; 4], [3; 4], [3; 4]],
            h: [if top { [4; 4] } else { [0; 4] }, [3; 4], [3; 4], [3; 4]],
        }
    }
    const INTRA_BS: [[MbBs; 2]; 2] = [
        [intra_bs(false, false), intra_bs(false, true)],
        [intra_bs(true, false), intra_bs(true, true)],
    ];
    INTRA_BS[(mb_x > 0) as usize][(mb_y > 0) as usize]
}
#[derive(Clone, Copy)]
#[repr(C, align(32))]
pub struct MbPack {
    pub nnz_mask: u16,
    pub inter: bool,
    pub mvx: [i16; 16],
    pub mvy: [i16; 16],
    pub mvx1: [i16; 16],
    pub mvy1: [i16; 16],
    pub ref1: [i32; 16],
    pub ref_id: [i32; 16],
}
impl Default for MbPack {
    fn default() -> Self {
        Self {
            nnz_mask: 0,
            inter: false,
            mvx: [0; 16],
            mvy: [0; 16],
            mvx1: [0; 16],
            mvy1: [0; 16],
            ref1: [NO_REF; 16],
            ref_id: [NO_REF; 16],
        }
    }
}

#[inline]
fn map_ref(mapped: bool, poc: &[i32], r: i32) -> i32 {
    if !mapped {
        r
    } else if r >= 0 {
        poc.get(r as usize).copied().unwrap_or(NO_REF)
    } else {
        NO_REF
    }
}
#[inline]
pub fn pack_mb(info: &BlockInfo, mb_x: usize, mb_y: usize, t8: bool) -> MbPack {
    let (bx0, by0) = (mb_x * 4, mb_y * 4);
    let w4 = info.w4;
    let base = by0 * w4 + bx0;
    if !info.inter[base] {
        return MbPack::default();
    }
    let mut rec = MbPack {
        inter: true,
        ..MbPack::default()
    };
    let map0 = !info.poc0.is_empty();
    let map1 = !info.poc1.is_empty();
    for r in 0..4 {
        let row = base + r * w4;
        let nnz = &info.nnz[row..row + 4];
        let mvr = &info.mv[row..row + 4];
        let rid = &info.ref_id[row..row + 4];
        for c in 0..4 {
            let k = r * 4 + c;
            rec.nnz_mask |= ((nnz[c] != 0) as u16) << k;
            rec.mvx[k] = mvr[c].0 as i16;
            rec.mvy[k] = mvr[c].1 as i16;
        }
        for c in 0..4 {
            rec.ref_id[r * 4 + c] = map_ref(map0, info.poc0, rid[c]);
        }
        if !info.ref_id1.is_empty() {
            let mv1r = &info.mv1[row..row + 4];
            let rid1 = &info.ref_id1[row..row + 4];
            for c in 0..4 {
                let k = r * 4 + c;
                let r1 = map_ref(map1, info.poc1, rid1[c]);
                rec.ref1[k] = r1;
                rec.mvx1[k] = mv1r[c].0 as i16;
                rec.mvy1[k] = mv1r[c].1 as i16;
            }
        }
    }
    if t8 {
        // Each 8x8 transform shares one nonzero flag across its four 4x4 blocks.
        for shift in [0, 2, 8, 10] {
            let group = 0b0011_0011 << shift;
            if rec.nnz_mask & group != 0 {
                rec.nnz_mask |= group;
            }
        }
    }
    rec
}
#[inline]
fn mb_uniform(p: &MbPack) -> bool {
    (1..16).all(|k| {
        p.ref_id[k] == p.ref_id[0]
            && p.mvx[k] == p.mvx[0]
            && p.mvy[k] == p.mvy[0]
            && p.ref1[k] == p.ref1[0]
            && p.mvx1[k] == p.mvx1[0]
            && p.mvy1[k] == p.mvy1[0]
    })
}
#[inline]
fn bs_motion_masks(p: &MbPack) -> (u16, u16) {
    let differs = |a: usize, b: usize| -> bool { pk_differs(p, a, p, b) };
    let (mut left, mut up) = (0u16, 0u16);
    for k in 0..16usize {
        if k % 4 != 0 && differs(k, k - 1) {
            left |= 1 << k;
        }
        if k >= 4 && differs(k, k - 4) {
            up |= 1 << k;
        }
    }
    (left & 0xEEEE, up & 0xFFF0)
}
#[inline(always)]
fn pk_differs(p: &MbPack, pk: usize, q: &MbPack, qk: usize) -> bool {
    let p_has1 = p.ref1[pk] != NO_REF;
    let q_has1 = q.ref1[qk] != NO_REF;
    if !p_has1 && !q_has1 {
        let far4 = |d: i16| (d.wrapping_add(3) as u16) >= 7;
        let far = far4(p.mvx[pk] - q.mvx[qk]) | far4(p.mvy[pk] - q.mvy[qk]);
        return (p.ref_id[pk] != q.ref_id[qk]) | ((p.ref_id[pk] != NO_REF) & far);
    }
    pk_differs_two_list(p, pk, q, qk)
}
#[inline(never)]
fn pk_differs_two_list(p: &MbPack, pk: usize, q: &MbPack, qk: usize) -> bool {
    let used = |b: &MbPack, k: usize| {
        let k = k & 15;
        let mut v = [(0i32, (0i32, 0i32)); 2];
        let mut n = 0usize;
        if b.ref_id[k] != NO_REF {
            v[n] = (b.ref_id[k], (b.mvx[k] as i32, b.mvy[k] as i32));
            n += 1;
        }
        if b.ref1[k] != NO_REF {
            v[n] = (b.ref1[k], (b.mvx1[k] as i32, b.mvy1[k] as i32));
            n += 1;
        }
        (v, n)
    };
    let (pv, pn) = used(p, pk);
    let (qv, qn) = used(q, qk);
    if pn != qn {
        return true;
    }
    let far = |a: (i32, i32), b: (i32, i32)| {
        let f = |d: i32| (d.wrapping_add(3) as u32) >= 7;
        f(a.0 - b.0) | f(a.1 - b.1)
    };
    match pn {
        0 => false,
        1 => pv[0].0 != qv[0].0 || far(pv[0].1, qv[0].1),
        _ => {
            let direct = !far(pv[0].1, qv[0].1) && !far(pv[1].1, qv[1].1);
            let swap = !far(pv[0].1, qv[1].1) && !far(pv[1].1, qv[0].1);
            if pv[0].0 == pv[1].0 {
                qv[0].0 != pv[0].0 || qv[1].0 != pv[0].0 || !(direct || swap)
            } else if pv[0].0 == qv[0].0 && pv[1].0 == qv[1].0 {
                !direct
            } else if pv[0].0 == qv[1].0 && pv[1].0 == qv[0].0 {
                !swap
            } else {
                true
            }
        }
    }
}
#[inline]
fn pk_nz(p: &MbPack, k: usize) -> bool {
    (p.nnz_mask >> k) & 1 != 0
}
#[inline]
fn pk_bs_inter(p: &MbPack, pk: usize, q: &MbPack, qk: usize) -> i32 {
    if pk_nz(p, pk) | pk_nz(q, qk) {
        return 2;
    }
    pk_differs(p, pk, q, qk) as i32
}
pub fn derive_mb_records(
    cur: &MbPack,
    left: Option<&MbPack>,
    top: Option<&MbPack>,
    mb_t8: bool,
) -> MbBs {
    let mut bs = MbBs::default();
    let (bs_v, bs_h) = (&mut bs.v, &mut bs.h);

    let uniform = mb_uniform(cur);
    if let Some(l) = left {
        bs_v[0] = if !l.inter {
            [4; 4]
        } else {
            core::array::from_fn(|seg| pk_bs_inter(l, seg * 4 + 3, cur, seg * 4) as u8)
        };
    }
    if let Some(t) = top {
        bs_h[0] = if !t.inter {
            [4; 4]
        } else {
            core::array::from_fn(|seg| pk_bs_inter(t, 12 + seg, cur, seg) as u8)
        };
    }
    if uniform && cur.nnz_mask == 0 {
        return bs;
    }
    let masks = if uniform {
        (0, 0)
    } else {
        bs_motion_masks(cur)
    };
    for be in 1..4usize {
        if mb_t8 && (be == 1 || be == 3) {
            continue;
        }
        if uniform {
            bs_v[be] = core::array::from_fn(|seg| {
                2 * (pk_nz(cur, seg * 4 + be) | pk_nz(cur, seg * 4 + be - 1)) as u8
            });
            bs_h[be] = core::array::from_fn(|seg| {
                2 * (pk_nz(cur, be * 4 + seg) | pk_nz(cur, (be - 1) * 4 + seg)) as u8
            });
        } else {
            let (left, up) = masks;
            bs_v[be] = core::array::from_fn(|seg| {
                let k = seg * 4 + be;
                if pk_nz(cur, k) | pk_nz(cur, k - 1) {
                    2
                } else {
                    ((left >> k) & 1) as u8
                }
            });
            bs_h[be] = core::array::from_fn(|seg| {
                let k = be * 4 + seg;
                if pk_nz(cur, k) | pk_nz(cur, k - 4) {
                    2
                } else {
                    ((up >> k) & 1) as u8
                }
            });
        }
    }
    bs
}
#[inline]
fn thresholds(qpav: i32, offset_a: i32, offset_b: i32) -> (i32, i32, [i32; 3]) {
    let ia = (qpav + offset_a).clamp(0, 51) as usize;
    let ib = (qpav + offset_b).clamp(0, 51) as usize;
    (ALPHA[ia], BETA[ib], TC0[ia])
}

fn tc0_of(values: [i32; 3], strength: i32) -> i32 {
    if (1..4).contains(&strength) {
        values[strength as usize - 1]
    } else {
        0
    }
}

pub fn filter_frame_rows(
    y: &mut [u8],
    u: &mut [u8],
    v: &mut [u8],
    mb_w: usize,
    rows: core::ops::Range<usize>,
    mb_qp: &[u8],
    chroma_qp_offset: i32,
    offset_a: i32,
    offset_b: i32,
    strengths: &[MbBs],
    transforms: &[bool],
) {
    let cw = mb_w * 16;
    let ccw = mb_w * 8;
    let qpc = |qpy_val: i32| {
        crate::h264::common::predict::chroma_qp((qpy_val + chroma_qp_offset).clamp(0, 51) as u8)
            as i32
    };
    for mb_y in rows {
        let row0 = mb_y * mb_w;
        let qp_row = &mb_qp[row0..][..mb_w];
        let qp_up_row = if mb_y > 0 {
            Some(&mb_qp[row0 - mb_w..][..mb_w])
        } else {
            None
        };
        for mb_x in 0..mb_w {
            let m = &strengths[row0 + mb_x];
            if m.v == [[0; 4]; 4] && m.h == [[0; 4]; 4] {
                continue;
            }
            let mb_t8 = transforms[row0 + mb_x];
            let qp_cur = qp_row[mb_x] as i32;
            let mut int_y: Option<(i32, i32, [i32; 3])> = None;
            for be in 0..4usize {
                if be == 0 && mb_x == 0 {
                    continue;
                }
                if mb_t8 && (be == 1 || be == 3) {
                    continue;
                }
                let mb_edge = be == 0;
                if m.v[be] == [0; 4] {
                    continue;
                }
                let bs4 = m.v[be].map(i32::from);
                let (alpha_y, beta_y, tc0a) = if mb_edge {
                    let ql = i32::from(qp_row[mb_x - 1]);
                    let qpav = (ql + qp_cur + 1) >> 1;
                    thresholds(qpav, offset_a, offset_b)
                } else {
                    *int_y.get_or_insert_with(|| thresholds(qp_cur, offset_a, offset_b))
                };
                if alpha_y == 0 || beta_y == 0 {
                    continue;
                }
                let x = mb_x * 16 + be * 4;
                for (seg, &bs) in bs4.iter().enumerate() {
                    if bs == 0 {
                        continue;
                    }
                    let tc0 = tc0_of(tc0a, bs);
                    for row in 0..4 {
                        let yy = mb_y * 16 + seg * 4 + row;
                        filter_luma_line_contig(y, yy * cw + x, bs, alpha_y, beta_y, tc0);
                    }
                }
            }
            for be in 0..4usize {
                if be == 0 && mb_y == 0 {
                    continue;
                }
                if mb_t8 && (be == 1 || be == 3) {
                    continue;
                }
                let mb_edge = be == 0;
                if m.h[be] == [0; 4] {
                    continue;
                }
                let bs4 = m.h[be].map(i32::from);
                let (alpha_y, beta_y, tc0a) = if mb_edge {
                    let qu = qp_up_row.map_or(qp_cur, |r| i32::from(r[mb_x]));
                    let qpav = (qu + qp_cur + 1) >> 1;
                    thresholds(qpav, offset_a, offset_b)
                } else {
                    *int_y.get_or_insert_with(|| thresholds(qp_cur, offset_a, offset_b))
                };
                if alpha_y == 0 || beta_y == 0 {
                    continue;
                }
                let yy = mb_y * 16 + be * 4;
                for (seg, &bs) in bs4.iter().enumerate() {
                    if bs == 0 {
                        continue;
                    }
                    let tc0 = tc0_of(tc0a, bs);
                    for col in 0..4 {
                        let x = mb_x * 16 + seg * 4 + col;
                        let line = Line {
                            base: yy * cw + x,
                            step: cw as isize,
                        };
                        filter_luma_line(y, &line, bs, alpha_y, beta_y, tc0);
                    }
                }
            }
            {
                let cur_qpc = qpc(qp_cur);
                let (alpha_cv, beta_cv, tc0cv) = if mb_x > 0 {
                    let ql = qp_row[mb_x - 1] as i32;
                    thresholds((qpc(ql) + cur_qpc + 1) >> 1, offset_a, offset_b)
                } else {
                    (0, 0, [0; 3])
                };
                let (alpha_ch, beta_ch, tc0ch) = if mb_y > 0 {
                    let qu = qp_up_row.map_or(qp_cur, |r| r[mb_x] as i32);
                    thresholds((qpc(qu) + cur_qpc + 1) >> 1, offset_a, offset_b)
                } else {
                    (0, 0, [0; 3])
                };
                let (alpha_ci, beta_ci, tc0ci) = thresholds(cur_qpc, offset_a, offset_b);
                for plane in [&mut *u, &mut *v] {
                    for cxe in [0usize, 4] {
                        if cxe == 0 && mb_x == 0 {
                            continue;
                        }
                        let mb_edge = cxe == 0;
                        let (alpha_c, beta_c, tc0c) = if mb_edge {
                            (alpha_cv, beta_cv, tc0cv)
                        } else {
                            (alpha_ci, beta_ci, tc0ci)
                        };
                        if alpha_c == 0 || beta_c == 0 {
                            continue;
                        }
                        let bs4 = m.v[cxe / 2].map(i32::from);
                        let x = mb_x * 8 + cxe;
                        for row in 0..8 {
                            let bs = bs4[(row * 2) / 4];
                            if bs == 0 {
                                continue;
                            }
                            let yy = mb_y * 8 + row;
                            filter_chroma_line_contig(
                                plane,
                                yy * ccw + x,
                                bs,
                                alpha_c,
                                beta_c,
                                tc0_of(tc0c, bs),
                            );
                        }
                    }
                    for cye in [0usize, 4] {
                        if cye == 0 && mb_y == 0 {
                            continue;
                        }
                        let mb_edge = cye == 0;
                        let (alpha_c, beta_c, tc0c) = if mb_edge {
                            (alpha_ch, beta_ch, tc0ch)
                        } else {
                            (alpha_ci, beta_ci, tc0ci)
                        };
                        if alpha_c == 0 || beta_c == 0 {
                            continue;
                        }
                        let bs4 = m.h[cye / 2].map(i32::from);
                        let yy = mb_y * 8 + cye;
                        for col in 0..8 {
                            let bs = bs4[(col * 2) / 4];
                            if bs == 0 {
                                continue;
                            }
                            let line = Line {
                                base: yy * ccw + (mb_x * 8 + col),
                                step: ccw as isize,
                            };
                            filter_chroma_line(plane, &line, bs, alpha_c, beta_c, tc0_of(tc0c, bs));
                        }
                    }
                }
            }
        }
    }
}

#[cfg(test)]
#[path = "../../../../tests/plain-libs/unit/h264/common/deblock.rs"]
mod tests;
