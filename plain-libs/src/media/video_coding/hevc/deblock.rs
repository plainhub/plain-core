// Adapted from rust_h265 0.4.1 for in-process video conversion (see SOURCE.json).
use crate::media::video_coding::hevc::cu_tree::PictureState;
use crate::media::video_coding::hevc::pixel::Pixel;
use crate::media::video_coding::hevc::pps::Pps;
use crate::media::video_coding::hevc::slice::SliceHeader;
use crate::media::video_coding::hevc::sps::Sps;
#[rustfmt::skip]
static BETA_TABLE: [u8; 52] = [
     0,  0,  0,  0,  0,  0,  0,  0,  0,  0,
     0,  0,  0,  0,  0,  0,  6,  7,  8,  9,
    10, 11, 12, 13, 14, 15, 16, 17, 18, 20,
    22, 24, 26, 28, 30, 32, 34, 36, 38, 40,
    42, 44, 46, 48, 50, 52, 54, 56, 58, 60,
    62, 64,
];
#[rustfmt::skip]
static TC_TABLE: [u8; 54] = [
    0, 0, 0, 0, 0, 0, 0,  0,  0,  0,  0,  0,  0,  0,  0,  0, 0, 0, 1,
    1, 1, 1, 1, 1, 1, 1,  1,  2,  2,  2,  2,  3,  3,  3,  3, 4, 4, 4,
    5, 5, 6, 6, 7, 8, 9, 10, 11, 13, 14, 16, 18, 20, 22, 24,
];
const MAX_QP: i32 = 51;
fn beta_lookup(qp: i32, beta_offset: i32, bit_depth: u8) -> i32 {
    let idx = (qp + beta_offset).clamp(0, MAX_QP) as usize;
    (BETA_TABLE[idx] as i32) << (bit_depth - 8)
}
fn tc_lookup(qp: i32, bs: i32, tc_offset: i32, bit_depth: u8) -> i32 {
    let idx = (qp + 2 * (bs - 1) + tc_offset).clamp(0, 53) as usize;
    (TC_TABLE[idx] as i32) << (bit_depth - 8)
}
fn chroma_qp_table(qp_i: i32) -> i32 {
    const QP_C: [i32; 14] = [29, 30, 31, 32, 33, 33, 34, 34, 35, 35, 36, 36, 37, 37];
    if qp_i < 30 {
        qp_i
    } else if qp_i > 43 {
        qp_i - 6
    } else {
        QP_C[(qp_i - 30) as usize]
    }
}
fn chroma_tc(
    qp_y: i32,
    qp_offset: i32,
    tc_offset: i32,
    bit_depth: u8,
    chroma_array_type: u32,
) -> i32 {
    let qp_i = (qp_y + qp_offset).clamp(0, 57);
    let qp = if chroma_array_type == 1 {
        chroma_qp_table(qp_i)
    } else {
        qp_i.min(51)
    };
    let idx = (qp + 2 + tc_offset).clamp(0, 53) as usize;
    (TC_TABLE[idx] as i32) << (bit_depth - 8)
}
type LumaSeg = [[i32; 4]; 8];
#[inline(always)]
fn load_luma_seg<P: Pixel>(plane: &[P], base: usize, xstride: isize, ystride: isize) -> LumaSeg {
    let mut seg = [[0i32; 4]; 8];
    if xstride == 1 {
        for l in 0..4 {
            let start = (base as isize + l as isize * ystride - 4) as usize;
            let line = &plane[start..start + 8];
            for t in 0..8 {
                seg[t][l] = line[t].to_i32();
            }
        }
    } else {
        for (t, tap) in seg.iter_mut().enumerate() {
            let start = (base as isize + (t as isize - 4) * xstride) as usize;
            for (v, &p) in tap.iter_mut().zip(&plane[start..start + 4]) {
                *v = p.to_i32();
            }
        }
    }
    seg
}
#[inline(always)]
fn store_luma_seg<P: Pixel>(
    plane: &mut [P],
    base: usize,
    xstride: isize,
    ystride: isize,
    seg: &LumaSeg,
    taps: std::ops::Range<usize>,
    bit_depth: u8,
) {
    if xstride == 1 {
        for l in 0..4 {
            let start = (base as isize + l as isize * ystride - 4) as usize;
            let line = &mut plane[start..start + 8];
            for t in taps.clone() {
                line[t] = P::from_i32_clamped(seg[t][l], bit_depth);
            }
        }
    } else {
        for t in taps {
            let start = (base as isize + (t as isize - 4) * xstride) as usize;
            for (p, &v) in plane[start..start + 4].iter_mut().zip(&seg[t]) {
                *p = P::from_i32_clamped(v, bit_depth);
            }
        }
    }
}
#[inline(always)]
fn luma_strong_seg(seg: &mut LumaSeg, tc2: i32) {
    let [p3, p2, p1, p0, q0, q1, q2, q3] = *seg;
    for l in 0..4 {
        let (p3, p2, p1, p0) = (p3[l], p2[l], p1[l], p0[l]);
        let (q0, q1, q2, q3) = (q0[l], q1[l], q2[l], q3[l]);
        let c = |new: i32, old: i32| old + (new - old).clamp(-tc2, tc2);
        seg[1][l] = c((2 * p3 + 3 * p2 + p1 + p0 + q0 + 4) >> 3, p2);
        seg[2][l] = c((p2 + p1 + p0 + q0 + 2) >> 2, p1);
        seg[3][l] = c((p2 + 2 * p1 + 2 * p0 + 2 * q0 + q1 + 4) >> 3, p0);
        seg[4][l] = c((p1 + 2 * p0 + 2 * q0 + 2 * q1 + q2 + 4) >> 3, q0);
        seg[5][l] = c((p0 + q0 + q1 + q2 + 2) >> 2, q1);
        seg[6][l] = c((2 * q3 + 3 * q2 + q1 + q0 + p0 + 4) >> 3, q2);
    }
}
#[inline(always)]
fn luma_weak_seg(seg: &mut LumaSeg, tc: i32, nd_p: i32, nd_q: i32) {
    let tc_2 = tc >> 1;
    let (mod_p1, mod_q1) = (nd_p > 1, nd_q > 1);
    let [_, p2, p1, p0, q0, q1, q2, _] = *seg;
    for l in 0..4 {
        let (p2, p1, p0, q0, q1, q2) = (p2[l], p1[l], p0[l], q0[l], q1[l], q2[l]);
        let raw = (9 * (q0 - p0) - 3 * (q1 - p1) + 8) >> 4;
        let on = raw.abs() < 10 * tc;
        let delta0 = raw.clamp(-tc, tc);
        let np1 = p1 + ((((p2 + p0 + 1) >> 1) - p1 + delta0) >> 1).clamp(-tc_2, tc_2);
        let nq1 = q1 + ((((q2 + q0 + 1) >> 1) - q1 - delta0) >> 1).clamp(-tc_2, tc_2);
        seg[3][l] = if on { p0 + delta0 } else { p0 };
        seg[4][l] = if on { q0 - delta0 } else { q0 };
        seg[2][l] = if on && mod_p1 { np1 } else { p1 };
        seg[5][l] = if on && mod_q1 { nq1 } else { q1 };
    }
}
fn loop_filter_chroma_weak<P: Pixel>(
    plane: &mut [P],
    base: usize,
    xstride: isize,
    ystride: isize,
    tc: i32,
    bit_depth: u8,
    [no_p, no_q]: [bool; 2],
) {
    for d in 0..4 {
        let line_off = d * ystride;
        let p1 = plane[(base as isize + line_off + (-2) * xstride) as usize].to_i32();
        let p0 = plane[(base as isize + line_off + (-1) * xstride) as usize].to_i32();
        let q0 = plane[(base as isize + line_off + 0 * xstride) as usize].to_i32();
        let q1 = plane[(base as isize + line_off + 1 * xstride) as usize].to_i32();
        let delta0 = ((((q0 - p0) * 4) + p1 - q1 + 4) >> 3).clamp(-tc, tc);
        if !no_p {
            plane[(base as isize + line_off + (-1) * xstride) as usize] =
                P::from_i32_clamped(p0 + delta0, bit_depth);
        }
        if !no_q {
            plane[(base as isize + line_off + 0 * xstride) as usize] =
                P::from_i32_clamped(q0 - delta0, bit_depth);
        }
    }
}
fn filter_luma_edge<P: Pixel>(
    plane: &mut [P],
    pix_base: usize,
    xstride: isize,
    ystride: isize,
    qp_avg: i32,
    bs0: i32,
    bs1: i32,
    beta_offset: i32,
    tc_offset: i32,
    bit_depth: u8,
    no_filter: [[bool; 2]; 2],
) {
    let beta = beta_lookup(qp_avg, beta_offset, bit_depth);
    let tcs = [
        if bs0 != 0 {
            tc_lookup(qp_avg, bs0, tc_offset, bit_depth)
        } else {
            0
        },
        if bs1 != 0 {
            tc_lookup(qp_avg, bs1, tc_offset, bit_depth)
        } else {
            0
        },
    ];
    for (j, &tc) in tcs.iter().enumerate() {
        if tc == 0 {
            continue;
        }
        let j_base = (pix_base as isize + (j as isize * 4) * ystride) as usize;
        let mut seg = load_luma_seg(plane, j_base, xstride, ystride);
        let [p3, p2, p1, p0, q0, q1, q2, q3] = seg;
        let dp = |l: usize| (p2[l] - 2 * p1[l] + p0[l]).abs();
        let dq = |l: usize| (q2[l] - 2 * q1[l] + q0[l]).abs();
        let (d0_p, d0_q, d3_p, d3_q) = (dp(0), dq(0), dp(3), dq(3));
        let d0 = d0_p + d0_q;
        let d3 = d3_p + d3_q;
        if d0 + d3 >= beta {
            continue;
        }
        let beta_3 = beta >> 3;
        let beta_2 = beta >> 2;
        let tc25 = (tc * 5 + 1) >> 1;
        let strong_line = |l: usize, d: i32| {
            (p3[l] - p0[l]).abs() + (q3[l] - q0[l]).abs() < beta_3
                && (p0[l] - q0[l]).abs() < tc25
                && (d << 1) < beta_2
        };
        if strong_line(0, d0) && strong_line(3, d3) {
            luma_strong_seg(&mut seg, tc << 1);
            if !no_filter[j][0] {
                store_luma_seg(plane, j_base, xstride, ystride, &seg, 1..4, bit_depth);
            }
            if !no_filter[j][1] {
                store_luma_seg(plane, j_base, xstride, ystride, &seg, 4..7, bit_depth);
            }
        } else {
            let side = (beta + (beta >> 1)) >> 3;
            let nd_p = if d0_p + d3_p < side { 2 } else { 1 };
            let nd_q = if d0_q + d3_q < side { 2 } else { 1 };
            luma_weak_seg(&mut seg, tc, nd_p, nd_q);
            if !no_filter[j][0] {
                store_luma_seg(plane, j_base, xstride, ystride, &seg, 2..4, bit_depth);
            }
            if !no_filter[j][1] {
                store_luma_seg(plane, j_base, xstride, ystride, &seg, 4..6, bit_depth);
            }
        }
    }
}
fn filter_chroma_edge<P: Pixel>(
    plane: &mut [P],
    pix_base: usize,
    xstride: isize,
    ystride: isize,
    qp0_avg: i32,
    qp1_avg: i32,
    qp_offset: i32,
    tc_offset: i32,
    bs0: i32,
    bs1: i32,
    bit_depth: u8,
    chroma_array_type: u32,
    no_filter: [[bool; 2]; 2],
) {
    let tcs = [
        if bs0 == 2 {
            chroma_tc(qp0_avg, qp_offset, tc_offset, bit_depth, chroma_array_type)
        } else {
            0
        },
        if bs1 == 2 {
            chroma_tc(qp1_avg, qp_offset, tc_offset, bit_depth, chroma_array_type)
        } else {
            0
        },
    ];
    for j in 0..2 {
        if tcs[j] == 0 {
            continue;
        }
        let j_base = (pix_base as isize + (j as isize * 4) * ystride) as usize;
        loop_filter_chroma_weak(
            plane,
            j_base,
            xstride,
            ystride,
            tcs[j],
            bit_depth,
            no_filter[j],
        );
    }
}
#[inline]
fn no_filter_at<P: Pixel>(state: &PictureState<P>, x: usize, y: usize) -> bool {
    state.any_no_filter
        && state
            .tab_no_filter
            .get((y >> 2) * state.min_pu_width + (x >> 2))
            .is_some_and(|&v| v != 0)
}
#[inline]
fn edge_no_filter<P: Pixel>(
    state: &PictureState<P>,
    p0: (usize, usize),
    q0: (usize, usize),
    step: (usize, usize),
) -> [[bool; 2]; 2] {
    if !state.any_no_filter {
        return [[false; 2]; 2];
    }
    let at = |(x, y): (usize, usize), k: usize| no_filter_at(state, x + k * step.0, y + k * step.1);
    [[at(p0, 0), at(q0, 0)], [at(p0, 1), at(q0, 1)]]
}
fn deblock_offsets<P: Pixel>(state: &PictureState<P>, x: usize, y: usize) -> (i32, i32) {
    let log2_ctb = state.log2_ctb_size as usize;
    let w_ctbs = state.width_in_ctbs;
    let rs = (y >> log2_ctb) * w_ctbs + (x >> log2_ctb);
    let (b, t) = state.tab_deblock_offsets.get(rs).copied().unwrap_or((0, 0));
    (b as i32, t as i32)
}
fn get_qp_y<P: Pixel>(state: &PictureState<P>, x: i32, y: i32) -> i32 {
    let xc = (x.max(0) >> state.log2_min_cb_size) as usize;
    let yc = (y.max(0) >> state.log2_min_cb_size) as usize;
    state.tab_qp_y[yc * state.min_cb_width + xc] as i32
}
fn read_bs(bs: &[u8], pic_w: usize, x: usize, y: usize) -> i32 {
    bs[(y >> 2) * (pic_w >> 2) + (x >> 2)] as i32
}
#[inline(always)]
fn bs_run_zero(bs: &[u8], bs_w: usize, row: usize, col: usize) -> bool {
    col + 16 <= bs_w
        && bs
            .get(row * bs_w + col..row * bs_w + col + 16)
            .is_some_and(|r| u128::from_ne_bytes(r.try_into().unwrap()) == 0)
}
#[inline]
fn skip_vertical_slice_boundary<P: Pixel>(state: &PictureState<P>, x: usize, y: usize) -> bool {
    let log2_ctb = state.log2_ctb_size as usize;
    let left_ctb_col = (x - 1) >> log2_ctb;
    let right_ctb_col = x >> log2_ctb;
    if left_ctb_col == right_ctb_col {
        return false; // not at a CTB column boundary
    }
    let ctb_width = state.width_in_ctbs;
    let ctb_row = y >> log2_ctb;
    let left_rs = ctb_row * ctb_width + left_ctb_col;
    let right_rs = ctb_row * ctb_width + right_ctb_col;
    if !state.filter_across_tiles && state.tab_tile_id[left_rs] != state.tab_tile_id[right_rs] {
        return true; // tile boundary, filtering across tiles disabled
    }
    if state.tab_slice_addr_rs[left_rs] == state.tab_slice_addr_rs[right_rs] {
        return false; // same slice
    }
    !state.filter_slice_edges[right_rs]
}
#[inline]
fn skip_horizontal_slice_boundary<P: Pixel>(state: &PictureState<P>, x: usize, y: usize) -> bool {
    let log2_ctb = state.log2_ctb_size as usize;
    let top_ctb_row = (y - 1) >> log2_ctb;
    let bot_ctb_row = y >> log2_ctb;
    if top_ctb_row == bot_ctb_row {
        return false; // not at a CTB row boundary
    }
    let ctb_width = state.width_in_ctbs;
    let ctb_col = x >> log2_ctb;
    let top_rs = top_ctb_row * ctb_width + ctb_col;
    let bot_rs = bot_ctb_row * ctb_width + ctb_col;
    if !state.filter_across_tiles && state.tab_tile_id[top_rs] != state.tab_tile_id[bot_rs] {
        return true; // tile boundary, filtering across tiles disabled
    }
    if state.tab_slice_addr_rs[top_rs] == state.tab_slice_addr_rs[bot_rs] {
        return false; // same slice
    }
    !state.filter_slice_edges[bot_rs]
}
pub fn deblock_picture<P: Pixel>(
    state: &mut PictureState<P>,
    sps: &Sps,
    pps: &Pps,
    _sh: &SliceHeader,
) {
    let pic_h = state.height as usize;
    let mut planes = [
        std::mem::take(&mut state.y_plane),
        std::mem::take(&mut state.u_plane),
        std::mem::take(&mut state.v_plane),
    ];
    let [y, u, v] = &mut planes;
    luma_vertical_edges(state, sps, y, 0, 0..pic_h);
    chroma_edges::<P, true>(state, sps, pps, [u, v], 0, 0..pic_h);
    luma_horizontal_edges(state, sps, y, 0, 0..pic_h);
    chroma_edges::<P, false>(state, sps, pps, [u, v], 0, 0..pic_h);
    let [y, u, v] = planes;
    state.y_plane = y;
    state.u_plane = u;
    state.v_plane = v;
}
pub(crate) fn luma_vertical_edges<P: Pixel>(
    state: &PictureState<P>,
    sps: &Sps,
    plane: &mut [P],
    row0: usize,
    rows: std::ops::Range<usize>,
) {
    let pic_w = state.width as usize;
    let stride_y = state.y_stride;
    let bs_w = pic_w >> 2;
    for y in rows.step_by(8) {
        let mut x = 8usize;
        while x < pic_w {
            if x & 63 == 8
                && bs_run_zero(&state.bs_vertical, bs_w, y >> 2, (x >> 2) - 2)
                && bs_run_zero(&state.bs_vertical, bs_w, (y >> 2) + 1, (x >> 2) - 2)
            {
                x += 56;
                continue;
            }
            if skip_vertical_slice_boundary(state, x, y) {
                x += 8;
                continue;
            }
            let bs0 = read_bs(&state.bs_vertical, pic_w, x, y);
            let bs1 = read_bs(&state.bs_vertical, pic_w, x, y + 4);
            if bs0 != 0 || bs1 != 0 {
                let qp_avg = (get_qp_y(state, x as i32 - 1, y as i32)
                    + get_qp_y(state, x as i32, y as i32)
                    + 1)
                    >> 1;
                let nf = edge_no_filter(state, (x - 1, y), (x, y), (0, 4));
                let (beta_offset, tc_offset) = deblock_offsets(state, x, y);
                filter_luma_edge::<P>(
                    plane,
                    (y - row0) * stride_y + x,
                    1,
                    stride_y as isize,
                    qp_avg,
                    bs0,
                    bs1,
                    beta_offset,
                    tc_offset,
                    sps.bit_depth_luma,
                    nf,
                );
            }
            x += 8;
        }
    }
}
pub(crate) fn luma_horizontal_edges<P: Pixel>(
    state: &PictureState<P>,
    sps: &Sps,
    plane: &mut [P],
    row0: usize,
    rows: std::ops::Range<usize>,
) {
    let pic_w = state.width as usize;
    let stride_y = state.y_stride;
    let bs_w = pic_w >> 2;
    for y in rows.step_by(8).filter(|&y| y > 0) {
        let mut x = 0usize;
        while x < pic_w {
            if x & 63 == 0 && bs_run_zero(&state.bs_horizontal, bs_w, y >> 2, x >> 2) {
                x += 64;
                continue;
            }
            if skip_horizontal_slice_boundary(state, x, y) {
                x += 8;
                continue;
            }
            let bs0 = read_bs(&state.bs_horizontal, pic_w, x, y);
            let bs1 = read_bs(&state.bs_horizontal, pic_w, x + 4, y);
            if bs0 != 0 || bs1 != 0 {
                let qp_avg = (get_qp_y(state, x as i32, y as i32 - 1)
                    + get_qp_y(state, x as i32, y as i32)
                    + 1)
                    >> 1;
                let nf = edge_no_filter(state, (x, y - 1), (x, y), (4, 0));
                let (beta_offset, tc_offset) = deblock_offsets(state, x, y);
                filter_luma_edge::<P>(
                    plane,
                    (y - row0) * stride_y + x,
                    stride_y as isize,
                    1,
                    qp_avg,
                    bs0,
                    bs1,
                    beta_offset,
                    tc_offset,
                    sps.bit_depth_luma,
                    nf,
                );
            }
            x += 8;
        }
    }
}
pub(crate) fn chroma_edges<P: Pixel, const VERT: bool>(
    state: &PictureState<P>,
    sps: &Sps,
    pps: &Pps,
    planes: [&mut [P]; 2],
    row0: usize,
    rows: std::ops::Range<usize>,
) {
    let chroma_array_type = sps.chroma_array_type();
    if chroma_array_type == 0 {
        return;
    }
    let pic_w = state.width as usize;
    let stride_uv = state.uv_stride;
    let cshift_w = state.chroma_shift_w as usize;
    let cshift_h = state.chroma_shift_h as usize;
    let step_x = 8usize << cshift_w; // vertical-edge column spacing (luma)
    let step_y = 8usize << cshift_h; // horizontal-edge row spacing (luma)
    let bs_dx = 4usize << cshift_w; // 2nd bS probe offset along a horiz edge
    let bs_dy = 4usize << cshift_h; // 2nd bS probe offset along a vert edge
    let offsets = [pps.pps_cb_qp_offset, pps.pps_cr_qp_offset];
    let [u_plane, v_plane] = planes;
    let mut planes = [u_plane, v_plane];
    for y_l in rows.step_by(step_y).filter(|&y| VERT || y > 0) {
        let mut x_l = if VERT { step_x } else { 0 };
        while x_l < pic_w {
            let skip = if VERT {
                skip_vertical_slice_boundary(state, x_l, y_l)
            } else {
                skip_horizontal_slice_boundary(state, x_l, y_l)
            };
            if skip {
                x_l += step_x;
                continue;
            }
            let (p, q, second) = if VERT {
                ((x_l - 1, y_l), (x_l, y_l), (x_l, y_l + bs_dy))
            } else {
                ((x_l, y_l - 1), (x_l, y_l), (x_l + bs_dx, y_l))
            };
            let bs_tab = if VERT {
                &state.bs_vertical
            } else {
                &state.bs_horizontal
            };
            let bs0 = read_bs(bs_tab, pic_w, x_l, y_l);
            let bs1 = read_bs(bs_tab, pic_w, second.0, second.1);
            if bs0 == 2 || bs1 == 2 {
                let avg = |(px, py): (usize, usize), (qx, qy): (usize, usize)| {
                    (get_qp_y(state, px as i32, py as i32)
                        + get_qp_y(state, qx as i32, qy as i32)
                        + 1)
                        >> 1
                };
                let along = if VERT { (0, bs_dy) } else { (bs_dx, 0) };
                let qp0_avg = avg(p, q);
                let qp1_avg = avg((p.0 + along.0, p.1 + along.1), second);
                let no_filter = edge_no_filter(state, p, q, along);
                let tc_offset = deblock_offsets(state, x_l, y_l).1;
                let pix_base = ((y_l >> cshift_h) - row0) * stride_uv + (x_l >> cshift_w);
                let (xstride, ystride) = if VERT {
                    (1, stride_uv as isize)
                } else {
                    (stride_uv as isize, 1)
                };
                for (plane, &qp_offset) in planes.iter_mut().zip(&offsets) {
                    filter_chroma_edge::<P>(
                        plane,
                        pix_base,
                        xstride,
                        ystride,
                        qp0_avg,
                        qp1_avg,
                        qp_offset,
                        tc_offset,
                        bs0,
                        bs1,
                        sps.bit_depth_chroma,
                        chroma_array_type,
                        no_filter,
                    );
                }
            }
            x_l += step_x;
        }
    }
}
