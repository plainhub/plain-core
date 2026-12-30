# [rustfmt :: skip] const ALPHA : [i32 ; 52] = [0 , 0 , 0 , 0 , 0 , 0 , 0 , 0 , 0 , 0 , 0 , 0 , 0 , 0 , 0 , 0 , 4 , 4 , 5 , 6 , 7 , 8 , 9 , 10 , 12 , 13 , 15 , 17 , 20 , 22 , 25 , 28 , 32 , 36 , 40 , 45 , 50 , 56 , 63 , 71 , 80 , 90 , 101 , 113 , 127 , 144 , 162 , 182 , 203 , 226 , 255 , 255 ,] ;
# [rustfmt :: skip] const BETA : [i32 ; 52] = [0 , 0 , 0 , 0 , 0 , 0 , 0 , 0 , 0 , 0 , 0 , 0 , 0 , 0 , 0 , 0 , 2 , 2 , 2 , 3 , 3 , 3 , 3 , 4 , 4 , 4 , 6 , 6 , 7 , 7 , 8 , 8 , 9 , 9 , 10 , 10 , 11 , 11 , 12 , 12 , 13 , 13 , 14 , 14 , 15 , 15 , 16 , 16 , 17 , 17 , 18 , 18 ,] ;
# [rustfmt :: skip] const TC0 : [[i32 ; 3] ; 52] = [[0 , 0 , 0] , [0 , 0 , 0] , [0 , 0 , 0] , [0 , 0 , 0] , [0 , 0 , 0] , [0 , 0 , 0] , [0 , 0 , 0] , [0 , 0 , 0] , [0 , 0 , 0] , [0 , 0 , 0] , [0 , 0 , 0] , [0 , 0 , 0] , [0 , 0 , 0] , [0 , 0 , 0] , [0 , 0 , 0] , [0 , 0 , 0] , [0 , 0 , 0] , [0 , 0 , 1] , [0 , 0 , 1] , [0 , 0 , 1] , [0 , 0 , 1] , [0 , 1 , 1] , [0 , 1 , 1] , [1 , 1 , 1] , [1 , 1 , 1] , [1 , 1 , 1] , [1 , 1 , 1] , [1 , 1 , 2] , [1 , 1 , 2] , [1 , 1 , 2] , [1 , 1 , 2] , [1 , 2 , 3] , [1 , 2 , 3] , [2 , 2 , 3] , [2 , 2 , 4] , [2 , 3 , 4] , [2 , 3 , 4] , [3 , 3 , 5] , [3 , 4 , 6] , [3 , 4 , 6] , [4 , 5 , 7] , [4 , 5 , 8] , [4 , 6 , 9] , [5 , 7 , 10] , [6 , 8 , 11] , [6 , 8 , 13] , [7 , 10 , 14] , [8 , 11 , 16] , [9 , 12 , 18] , [10 , 13 , 20] , [11 , 15 , 23] , [13 , 17 , 25] ,] ;
#[inline(always)]
fn filter_line<const LUMA: bool>(
    plane: &mut [u8],
    base: usize,
    step: usize,
    bs: u8,
    alpha: i32,
    beta: i32,
    tc0: i32,
) {
    // The edge lies between p0 and q0 in the sequence p3..p0, q0..q3.
    let w = &mut plane[base - 4 * step..][..7 * step + 1];
    let p1 = i32::from(w[2 * step]);
    let p0 = i32::from(w[3 * step]);
    let q0 = i32::from(w[4 * step]);
    let q1 = i32::from(w[5 * step]);
    let diff = (p0 - q0).abs();
    if (diff >= alpha) | ((p1 - p0).abs() >= beta) | ((q1 - q0).abs() >= beta) {
        return;
    }
    let p2 = i32::from(w[step]);
    let q2 = i32::from(w[6 * step]);
    let ap = LUMA && (p2 - p0).abs() < beta;
    let aq = LUMA && (q2 - q0).abs() < beta;
    if bs < 4 {
        let tc = tc0
            + if LUMA {
                i32::from(ap) + i32::from(aq)
            } else {
                1
            };
        let delta = ((4 * (q0 - p0) + p1 - q1 + 4) >> 3).clamp(-tc, tc);
        w[3 * step] = (p0 + delta).clamp(0, 255) as u8;
        w[4 * step] = (q0 - delta).clamp(0, 255) as u8;
        let avg = (p0 + q0 + 1) >> 1;
        if ap {
            w[2 * step] = ((p2 + avg) >> 1).clamp(p1 - tc0, p1 + tc0) as u8;
        }
        if aq {
            w[5 * step] = ((q2 + avg) >> 1).clamp(q1 - tc0, q1 + tc0) as u8;
        }
    } else {
        let strong = diff < (alpha >> 2) + 2;
        if strong && ap {
            w[3 * step] = ((p2 + 2 * p1 + 2 * p0 + 2 * q0 + q1 + 4) >> 3) as u8;
            w[2 * step] = ((p2 + p1 + p0 + q0 + 2) >> 2) as u8;
            w[step] = ((2 * i32::from(w[0]) + 3 * p2 + p1 + p0 + q0 + 4) >> 3) as u8;
        } else {
            w[3 * step] = ((2 * p1 + p0 + q1 + 2) >> 2) as u8;
        }
        if strong && aq {
            w[4 * step] = ((q2 + 2 * q1 + 2 * q0 + 2 * p0 + p1 + 4) >> 3) as u8;
            w[5 * step] = ((q2 + q1 + q0 + p0 + 2) >> 2) as u8;
            w[6 * step] = ((2 * i32::from(w[7 * step]) + 3 * q2 + q1 + q0 + p0 + 4) >> 3) as u8;
        } else {
            w[4 * step] = ((2 * q1 + q0 + p1 + 2) >> 2) as u8;
        }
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
type Thresholds = (i32, i32, [i32; 3]);

#[inline]
fn thresholds(qpav: i32, offset_a: i32, offset_b: i32) -> Thresholds {
    let ia = (qpav + offset_a).clamp(0, 51) as usize;
    let ib = (qpav + offset_b).clamp(0, 51) as usize;
    (ALPHA[ia], BETA[ib], TC0[ia])
}

#[inline(always)]
fn filter_edge<const LUMA: bool>(
    plane: &mut [u8],
    base: usize,
    along: usize,
    across: usize,
    strength: [u8; 4],
    (alpha, beta, limits): Thresholds,
) {
    let count = if LUMA { 4 } else { 2 };
    for (segment, bs) in strength.into_iter().enumerate() {
        if bs == 0 {
            continue;
        }
        let limit = if bs == 4 {
            0
        } else {
            limits[usize::from(bs) - 1]
        };
        for i in segment * count..(segment + 1) * count {
            filter_line::<LUMA>(plane, base + i * along, across, bs, alpha, beta, limit);
        }
    }
}

#[inline]
fn filter_plane<const LUMA: bool>(
    plane: &mut [u8],
    base: usize,
    stride: usize,
    bs: &MbBs,
    t8: bool,
    [inside, left, top]: [Thresholds; 3],
) {
    let step = if LUMA && !t8 { 1 } else { 2 };
    let size = if LUMA { 4 } else { 2 };
    for (edges, along, across, outer) in [(&bs.v, stride, 1, left), (&bs.h, 1, stride, top)] {
        if outer.0 != 0 && outer.1 != 0 {
            filter_edge::<LUMA>(plane, base, along, across, edges[0], outer);
        }
        if inside.0 == 0 || inside.1 == 0 {
            continue;
        }

        for edge in (step..4).step_by(step) {
            filter_edge::<LUMA>(
                plane,
                base + edge * size * across,
                along,
                across,
                edges[edge],
                inside,
            );
        }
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
    let chroma = |qp: i32| {
        i32::from(crate::h264::common::predict::chroma_qp(
            (qp + chroma_qp_offset).clamp(0, 51) as u8,
        ))
    };
    let limits = |qp| thresholds(qp, offset_a, offset_b);
    for mb_y in rows {
        for mb_x in 0..mb_w {
            let index = mb_y * mb_w + mb_x;
            let m = &strengths[index];
            if m.v == [[0; 4]; 4] && m.h == [[0; 4]; 4] {
                continue;
            }
            let qp = i32::from(mb_qp[index]);
            let qpc = chroma(qp);
            let boundary = |delta| {
                let other = i32::from(mb_qp[index - delta]);
                (
                    limits((qp + other + 1) >> 1),
                    limits((qpc + chroma(other) + 1) >> 1),
                )
            };
            let (y_left, c_left) = if mb_x > 0 {
                boundary(1)
            } else {
                Default::default()
            };
            let (y_top, c_top) = if mb_y > 0 {
                boundary(mb_w)
            } else {
                Default::default()
            };
            let y_base = (mb_y * cw + mb_x) * 16;
            let c_base = (mb_y * ccw + mb_x) * 8;
            filter_plane::<true>(
                y,
                y_base,
                cw,
                m,
                transforms[index],
                [limits(qp), y_left, y_top],
            );
            let chroma_limits = [limits(qpc), c_left, c_top];
            for plane in [&mut *u, &mut *v] {
                filter_plane::<false>(plane, c_base, ccw, m, false, chroma_limits);
            }
        }
    }
}

#[cfg(test)]
#[path = "../../../../tests/plain-libs/unit/h264/common/deblock.rs"]
mod tests;
