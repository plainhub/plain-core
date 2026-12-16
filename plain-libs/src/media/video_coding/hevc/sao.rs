// Adapted from rust_h265 0.4.1 for in-process video conversion (see SOURCE.json).
use crate::media::video_coding::hevc::cabac::{CabacContexts, CabacReader};
use crate::media::video_coding::hevc::cabac_tables::ctx;
use crate::media::video_coding::hevc::cu_tree::PictureState;
use crate::media::video_coding::hevc::pixel::Pixel;
use crate::media::video_coding::hevc::slice::SliceHeader;
use crate::media::video_coding::hevc::sps::Sps;
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SaoType {
    #[default]
    NotApplied,
    Band,
    Edge,
}
#[derive(Debug, Clone, Default)]
pub struct SaoParams {
    pub type_idx: [SaoType; 3],
    pub offset_val: [[i16; 5]; 3],
    pub eo_class: [u8; 3],
    pub band_position: [u8; 3],
}
const SAO_EO_HORIZ: u8 = 0;
const SAO_EO_VERT: u8 = 1;
const SAO_EO_135D: u8 = 2;
const SAO_EO_45D: u8 = 3;
fn decode_sao_merge_flag(cabac: &mut CabacReader, contexts: &mut CabacContexts) -> u32 {
    cabac.decode_bin(&mut contexts.state[ctx::SAO_MERGE_FLAG])
}
fn decode_sao_type_idx(cabac: &mut CabacReader, contexts: &mut CabacContexts) -> SaoType {
    if cabac.decode_bin(&mut contexts.state[ctx::SAO_TYPE_IDX]) == 0 {
        SaoType::NotApplied
    } else if cabac.decode_bypass() == 0 {
        SaoType::Band
    } else {
        SaoType::Edge
    }
}
fn decode_sao_offset_abs(cabac: &mut CabacReader, bit_depth: u8) -> u32 {
    let length = (1u32 << (bit_depth.min(10) - 5)) - 1;
    let mut i = 0u32;
    while i < length && cabac.decode_bypass() != 0 {
        i += 1;
    }
    i
}
fn decode_sao_offset_sign(cabac: &mut CabacReader) -> u32 {
    cabac.decode_bypass()
}
fn decode_sao_band_position(cabac: &mut CabacReader) -> u32 {
    let mut value = cabac.decode_bypass();
    for _ in 0..4 {
        value = (value << 1) | cabac.decode_bypass();
    }
    value
}
fn decode_sao_eo_class(cabac: &mut CabacReader) -> u32 {
    let hi = cabac.decode_bypass();
    let lo = cabac.decode_bypass();
    (hi << 1) | lo
}
pub fn decode_sao_param<P: Pixel>(
    cabac: &mut CabacReader,
    contexts: &mut CabacContexts,
    state: &mut PictureState<P>,
    sps: &Sps,
    pps: &crate::media::video_coding::hevc::pps::Pps,
    sh: &SliceHeader,
    rx: usize,
    ry: usize,
) {
    if !sh.slice_sao_luma_flag && !sh.slice_sao_chroma_flag {
        return;
    }
    let pic_w_in_ctbs = sps
        .pic_width_in_luma_samples
        .div_ceil(1u32 << sps.ctb_log2_size_y) as usize;
    let mut sao = SaoParams::default();
    let mut sao_merge_left = 0u32;
    let mut sao_merge_up = 0u32;
    let ctb_rs = ry * pic_w_in_ctbs + rx;
    let cur_slice = state.tab_slice_addr_rs[ctb_rs];
    let same_tile = |rs: usize| state.tab_tile_id.get(rs) == state.tab_tile_id.get(ctb_rs);
    let left_avail =
        rx > 0 && state.tab_slice_addr_rs[ctb_rs - 1] == cur_slice && same_tile(ctb_rs - 1);
    let up_avail = ry > 0
        && state.tab_slice_addr_rs[ctb_rs - pic_w_in_ctbs] == cur_slice
        && same_tile(ctb_rs - pic_w_in_ctbs);
    if left_avail {
        sao_merge_left = decode_sao_merge_flag(cabac, contexts);
    }
    if up_avail && sao_merge_left == 0 {
        sao_merge_up = decode_sao_merge_flag(cabac, contexts);
    }
    if sao_merge_left != 0 {
        sao = state.sao_params[ry * pic_w_in_ctbs + (rx - 1)].clone();
    } else if sao_merge_up != 0 {
        sao = state.sao_params[(ry - 1) * pic_w_in_ctbs + rx].clone();
    } else {
        for c_idx in 0..3 {
            let plane_enabled = if c_idx == 0 {
                sh.slice_sao_luma_flag
            } else {
                sh.slice_sao_chroma_flag
            };
            if !plane_enabled {
                sao.type_idx[c_idx] = SaoType::NotApplied;
                continue;
            }
            if c_idx == 2 {
                sao.type_idx[2] = sao.type_idx[1];
                sao.eo_class[2] = sao.eo_class[1];
            } else {
                sao.type_idx[c_idx] = decode_sao_type_idx(cabac, contexts);
            }
            if sao.type_idx[c_idx] == SaoType::NotApplied {
                continue;
            }
            let mut offset_abs = [0u32; 4];
            for v in offset_abs.iter_mut() {
                let bd = if c_idx == 0 {
                    sps.bit_depth_luma
                } else {
                    sps.bit_depth_chroma
                };
                *v = decode_sao_offset_abs(cabac, bd);
            }
            let log2_offset_scale = if c_idx == 0 {
                pps.log2_sao_offset_scale_luma
            } else {
                pps.log2_sao_offset_scale_chroma
            };
            if sao.type_idx[c_idx] == SaoType::Band {
                let mut offset_sign = [0u32; 4];
                for (i, &abs) in offset_abs.iter().enumerate() {
                    if abs != 0 {
                        offset_sign[i] = decode_sao_offset_sign(cabac);
                    }
                }
                sao.band_position[c_idx] = decode_sao_band_position(cabac) as u8;
                sao.offset_val[c_idx][0] = 0;
                for (i, &abs) in offset_abs.iter().enumerate() {
                    let mut v = abs as i16;
                    if offset_sign[i] != 0 {
                        v = -v;
                    }
                    sao.offset_val[c_idx][i + 1] = v << log2_offset_scale;
                }
            } else {
                if c_idx != 2 {
                    sao.eo_class[c_idx] = decode_sao_eo_class(cabac) as u8;
                }
                sao.offset_val[c_idx][0] = 0;
                for (i, &abs) in offset_abs.iter().enumerate() {
                    let mut v = abs as i16;
                    if i > 1 {
                        v = -v;
                    }
                    sao.offset_val[c_idx][i + 1] = v << log2_offset_scale;
                }
            }
        }
    }
    state.sao_params[ry * pic_w_in_ctbs + rx] = sao;
}
fn sao_band_filter<P: Pixel>(
    dst: &mut [P],
    dst_row0: usize,
    src: &[P],
    stride_dst: usize,
    stride_src: usize,
    offset_val: &[i16; 5],
    sao_left_class: u8,
    width: usize,
    height: usize,
    x0: usize,
    y0: usize,
    bit_depth: u8,
) {
    let mut offset_table = [0i16; 32];
    for k in 0..4 {
        offset_table[(k + sao_left_class as usize) & 31] = offset_val[k + 1];
    }
    let shift = bit_depth - 5;
    for y in 0..height {
        for x in 0..width {
            let sample = src[(y0 + y) * stride_src + (x0 + x)].to_i32();
            let band = (sample >> shift) & 31;
            let new_val = sample + offset_table[band as usize] as i32;
            dst[(y0 + y - dst_row0) * stride_dst + (x0 + x)] =
                P::from_i32_clamped(new_val, bit_depth);
        }
    }
}
#[inline]
fn cmp(a: i32, b: i32) -> i32 {
    (a > b) as i32 - (a < b) as i32
}
fn sao_edge_filter<P: Pixel>(
    dst: &mut [P],
    dst_row0: usize,
    src: &[P],
    stride_dst: usize,
    stride_src: usize,
    offset_val: &[i16; 5],
    eo: u8,
    width: usize,
    height: usize,
    x0: usize,
    y0: usize,
    avail: &[[bool; 3]; 3],
    bit_depth: u8,
) {
    static EDGE_IDX: [usize; 5] = [1, 2, 0, 3, 4];
    let (a_dx, a_dy, b_dx, b_dy): (isize, isize, isize, isize) = match eo {
        SAO_EO_HORIZ => (-1, 0, 1, 0),
        SAO_EO_VERT => (0, -1, 0, 1),
        SAO_EO_135D => (-1, -1, 1, 1),
        SAO_EO_45D => (1, -1, -1, 1),
        _ => return,
    };
    let (w, h) = (width as isize, height as isize);
    let region = |v: isize, n: isize| -> usize {
        if v < 0 {
            0
        } else if v >= n {
            2
        } else {
            1
        }
    };
    let neighbour_ok = |x: isize, y: isize, dx: isize, dy: isize| -> bool {
        avail[region(y + dy, h)][region(x + dx, w)]
    };
    let a_off = a_dy * stride_src as isize + a_dx;
    let b_off = b_dy * stride_src as isize + b_dx;
    let off_by_sum: [i32; 5] = std::array::from_fn(|k| offset_val[EDGE_IDX[k]] as i32);
    let edge = |c: i32, a: i32, b: i32| c + off_by_sum[(2 + cmp(c, a) + cmp(c, b)) as usize];
    let edge_ok =
        |x: isize, y: isize| neighbour_ok(x, y, a_dx, a_dy) && neighbour_ok(x, y, b_dx, b_dy);
    for y in 0..height {
        let yi = y as isize;
        let interior_ok =
            width > 2 && avail[region(yi + a_dy, h)][1] && avail[region(yi + b_dy, h)][1];
        let first_ok = edge_ok(0, yi);
        let last_ok = width > 1 && edge_ok(width as isize - 1, yi);
        let (start, end) = if interior_ok {
            (
                if first_ok { 0 } else { 1 },
                if last_ok { width } else { width - 1 },
            )
        } else {
            (0, 0)
        };
        if start < end {
            let n = end - start;
            let row = (y0 + y) * stride_src + x0 + start;
            let cur = &src[row..row + n];
            let a = &src[(row as isize + a_off) as usize..][..n];
            let b = &src[(row as isize + b_off) as usize..][..n];
            let drow = (y0 + y - dst_row0) * stride_dst + x0 + start;
            let out = &mut dst[drow..drow + n];
            edge_offset_row(out, cur, a, b, &off_by_sum, bit_depth);
        }
        let edges: &[usize] = if width == 1 { &[0] } else { &[0, width - 1] };
        for &x in edges {
            if x >= start && x < end {
                continue;
            }
            let xi = x as isize;
            if edge_ok(xi, yi) {
                let si = (y0 + y) * stride_src + x0 + x;
                let cur = src[si].to_i32();
                let a = src[(si as isize + a_off) as usize].to_i32();
                let b = src[(si as isize + b_off) as usize].to_i32();
                dst[(y0 + y - dst_row0) * stride_dst + x0 + x] =
                    P::from_i32_clamped(edge(cur, a, b), bit_depth);
            }
        }
    }
}
#[inline(always)]
fn edge_offset_row<P: Pixel>(
    out: &mut [P],
    cur: &[P],
    a: &[P],
    b: &[P],
    off_by_sum: &[i32; 5],
    bit_depth: u8,
) {
    let [o_m2, o_m1, _, o_p1, o_p2] = off_by_sum.map(|o| o as i16);
    let max = ((1i32 << bit_depth) - 1) as i16;
    for (((o, &c), &a), &b) in out.iter_mut().zip(cur).zip(a).zip(b) {
        let v = edge_offset_px(
            c.to_i32() as i16,
            a.to_i32() as i16,
            b.to_i32() as i16,
            [o_m2, o_m1, o_p1, o_p2],
            max,
        );
        *o = P::from_i32_clamped(v as i32, bit_depth);
    }
}
#[inline(always)]
fn edge_offset_px(c: i16, a: i16, b: i16, offs: [i16; 4], max: i16) -> i16 {
    let s = (c > a) as i16 - (c < a) as i16 + (c > b) as i16 - (c < b) as i16;
    let off = if s == -2 {
        offs[0]
    } else if s == -1 {
        offs[1]
    } else if s == 1 {
        offs[2]
    } else if s == 2 {
        offs[3]
    } else {
        0
    };
    (c + off).clamp(0, max)
}
#[inline]
fn sao_skip_slice_boundary<P: Pixel>(state: &PictureState<P>, rs_a: usize, rs_b: usize) -> bool {
    if !state.filter_across_tiles && state.tab_tile_id[rs_a] != state.tab_tile_id[rs_b] {
        return true; // tile boundary, filtering across tiles disabled
    }
    if state.tab_slice_addr_rs[rs_a] == state.tab_slice_addr_rs[rs_b] {
        return false;
    }
    let later = if state.tab_ctb_ts[rs_a] > state.tab_ctb_ts[rs_b] {
        rs_a
    } else {
        rs_b
    };
    !state.filter_slice_edges[later]
}
pub fn apply_sao_picture<P: Pixel>(state: &mut PictureState<P>, sps: &Sps) {
    if !sps.sample_adaptive_offset_enabled_flag || !any_sao(state) {
        return;
    }
    let pic_h = state.height as usize;
    let ctb_size = 1usize << sps.ctb_log2_size_y;
    let pic_h_in_ctbs = pic_h.div_ceil(ctb_size);
    let mut planes = [
        std::mem::take(&mut state.y_plane),
        std::mem::take(&mut state.u_plane),
        std::mem::take(&mut state.v_plane),
    ];
    let mut snapshot = std::mem::take(&mut state.sao_snapshot);
    for (s, p) in snapshot.iter_mut().zip(&planes) {
        s.clone_from(p);
    }
    let src = [&snapshot[0][..], &snapshot[1][..], &snapshot[2][..]];
    sao_ctb_rows(
        state,
        sps,
        src,
        planes.each_mut().map(|v| (v.as_mut_slice(), 0)),
        0..pic_h_in_ctbs,
    );
    let [y, u, v] = planes;
    state.y_plane = y;
    state.u_plane = u;
    state.v_plane = v;
    let src = [&snapshot[0][..], &snapshot[1][..], &snapshot[2][..]];
    let block_rows = state.tab_no_filter.len() / state.min_pu_width.max(1);
    restore_no_filter(state, src, 0..block_rows);
    state.sao_snapshot = snapshot;
}
pub(crate) fn any_sao<P: Pixel>(state: &PictureState<P>) -> bool {
    (0..state.sao_params.len()).any(|i| {
        state.sao_params[i]
            .type_idx
            .iter()
            .any(|&t| t != SaoType::NotApplied)
    })
}
pub(crate) fn sao_ctb_rows<P: Pixel>(
    state: &PictureState<P>,
    sps: &Sps,
    [y_src, u_src, v_src]: [&[P]; 3],
    band: [(&mut [P], usize); 3],
    rows: std::ops::Range<usize>,
) {
    let [(y_band, y_row0), (u_band, c_row0), (v_band, _)] = band;
    let pic_w = state.width as usize;
    let pic_h = state.height as usize;
    let pic_w_c = (state.width >> state.chroma_shift_w) as usize;
    let pic_h_c = (state.height >> state.chroma_shift_h) as usize;
    let ctb_size = 1usize << sps.ctb_log2_size_y;
    let pic_w_in_ctbs = pic_w.div_ceil(ctb_size);
    let pic_h_in_ctbs = pic_h.div_ceil(ctb_size);
    for ry in rows.clone() {
        for rx in 0..pic_w_in_ctbs {
            let ctb_rs = ry * pic_w_in_ctbs + rx;
            let sao = state.sao_params[ctb_rs].clone();
            let mut avail = [[false; 3]; 3];
            for (dy, row) in avail.iter_mut().enumerate() {
                for (dx, ok) in row.iter_mut().enumerate() {
                    let (nx, ny) = ((rx + dx).wrapping_sub(1), (ry + dy).wrapping_sub(1));
                    *ok = nx < pic_w_in_ctbs
                        && ny < pic_h_in_ctbs
                        && (nx == rx && ny == ry
                            || !sao_skip_slice_boundary(state, ctb_rs, ny * pic_w_in_ctbs + nx));
                }
            }
            if sao.type_idx[0] != SaoType::NotApplied {
                let x0 = rx * ctb_size;
                let y0 = ry * ctb_size;
                let w = (x0 + ctb_size).min(pic_w) - x0;
                let h = (y0 + ctb_size).min(pic_h) - y0;
                let bit_depth_y = sps.bit_depth_luma;
                match sao.type_idx[0] {
                    SaoType::Band => sao_band_filter::<P>(
                        y_band,
                        y_row0,
                        y_src,
                        state.y_stride,
                        state.y_stride,
                        &sao.offset_val[0],
                        sao.band_position[0],
                        w,
                        h,
                        x0,
                        y0,
                        bit_depth_y,
                    ),
                    SaoType::Edge => sao_edge_filter::<P>(
                        y_band,
                        y_row0,
                        y_src,
                        state.y_stride,
                        state.y_stride,
                        &sao.offset_val[0],
                        sao.eo_class[0],
                        w,
                        h,
                        x0,
                        y0,
                        &avail,
                        bit_depth_y,
                    ),
                    SaoType::NotApplied => {}
                }
            }
            if state.chroma_array_type != 0 {
                let ctb_c_w = ctb_size >> state.chroma_shift_w;
                let ctb_c_h = ctb_size >> state.chroma_shift_h;
                let x0_c = rx * ctb_c_w;
                let y0_c = ry * ctb_c_h;
                let w_c = (x0_c + ctb_c_w).min(pic_w_c) - x0_c;
                let h_c = (y0_c + ctb_c_h).min(pic_h_c) - y0_c;
                for c_idx in 1..=2 {
                    if sao.type_idx[c_idx] == SaoType::NotApplied {
                        continue;
                    }
                    let (dst_plane, src_plane) = if c_idx == 1 {
                        (&mut *u_band, u_src)
                    } else {
                        (&mut *v_band, v_src)
                    };
                    let bit_depth_c = sps.bit_depth_chroma;
                    match sao.type_idx[c_idx] {
                        SaoType::Band => sao_band_filter::<P>(
                            dst_plane,
                            c_row0,
                            src_plane,
                            state.uv_stride,
                            state.uv_stride,
                            &sao.offset_val[c_idx],
                            sao.band_position[c_idx],
                            w_c,
                            h_c,
                            x0_c,
                            y0_c,
                            bit_depth_c,
                        ),
                        SaoType::Edge => sao_edge_filter::<P>(
                            dst_plane,
                            c_row0,
                            src_plane,
                            state.uv_stride,
                            state.uv_stride,
                            &sao.offset_val[c_idx],
                            sao.eo_class[c_idx],
                            w_c,
                            h_c,
                            x0_c,
                            y0_c,
                            &avail,
                            bit_depth_c,
                        ),
                        SaoType::NotApplied => {}
                    }
                }
            }
        }
    }
}
pub(crate) fn restore_no_filter<P: Pixel>(
    state: &mut PictureState<P>,
    [y_src, u_src, v_src]: [&[P]; 3],
    block_rows: std::ops::Range<usize>,
) {
    if state.any_no_filter {
        let (csw, csh) = (state.chroma_shift_w as usize, state.chroma_shift_h as usize);
        let (ys, uvs) = (state.y_stride, state.uv_stride);
        for by in block_rows {
            for bx in 0..state.min_pu_width {
                if state.tab_no_filter[by * state.min_pu_width + bx] == 0 {
                    continue;
                }
                let (x, y) = (bx * 4, by * 4);
                for r in y..y + 4 {
                    let o = r * ys + x;
                    if o + 4 <= state.y_plane.len() {
                        state.y_plane[o..o + 4].copy_from_slice(&y_src[o..o + 4]);
                    }
                }
                let (cx, cy, cw, ch) = (x >> csw, y >> csh, 4 >> csw, 4 >> csh);
                for r in cy..cy + ch {
                    let o = r * uvs + cx;
                    if o + cw <= state.u_plane.len() {
                        state.u_plane[o..o + cw].copy_from_slice(&u_src[o..o + cw]);
                        state.v_plane[o..o + cw].copy_from_slice(&v_src[o..o + cw]);
                    }
                }
            }
        }
    }
}
