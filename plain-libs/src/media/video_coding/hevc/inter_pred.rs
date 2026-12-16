// Adapted from rust_h265 0.4.1 for in-process video conversion (see SOURCE.json).
use crate::media::video_coding::hevc::cu_tree::PictureState;
use crate::media::video_coding::hevc::dpb::DecodedPicture;
use crate::media::video_coding::hevc::pixel::Pixel;
use std::sync::Arc;
const QPEL_FILTER: [[i16; 8]; 4] = [
    [0, 0, 0, 64, 0, 0, 0, 0],
    [-1, 4, -10, 58, 17, -5, 1, 0],
    [-1, 4, -11, 40, 40, -11, 4, -1],
    [0, 1, -5, 17, 58, -10, 4, -1],
];
const EPEL_FILTER: [[i16; 4]; 8] = [
    [0, 64, 0, 0],
    [-2, 58, 10, -2],
    [-4, 54, 16, -2],
    [-6, 46, 28, -4],
    [-4, 36, 36, -4],
    [-4, 28, 46, -6],
    [-2, 16, 54, -4],
    [-2, 10, 58, -2],
];
const MAX_PB_SIZE: usize = 64;
const QPEL_TMP_ROWS: usize = MAX_PB_SIZE + 3 + 4;
const MAX_PB_LUMA: usize = MAX_PB_SIZE * MAX_PB_SIZE;
const MAX_PB_CHROMA: usize = MAX_PB_SIZE * MAX_PB_SIZE;
pub(crate) const MC_TMP_LEN: usize = QPEL_TMP_ROWS * MAX_PB_SIZE;
pub struct McScratch<P: Pixel> {
    luma0: Vec<i16>,
    luma1: Vec<i16>,
    cb0: Vec<i16>,
    cr0: Vec<i16>,
    cb1: Vec<i16>,
    cr1: Vec<i16>,
    tmp: Vec<i16>,
    edge: Vec<P>,
}
impl<P: Pixel> Default for McScratch<P> {
    fn default() -> Self {
        Self {
            luma0: Vec::new(),
            luma1: Vec::new(),
            cb0: Vec::new(),
            cr0: Vec::new(),
            cb1: Vec::new(),
            cr1: Vec::new(),
            tmp: Vec::new(),
            edge: Vec::new(),
        }
    }
}
impl<P: Pixel> McScratch<P> {
    pub fn new() -> Self {
        Self {
            luma0: vec![0; MAX_PB_LUMA],
            luma1: vec![0; MAX_PB_LUMA],
            cb0: vec![0; MAX_PB_CHROMA],
            cr0: vec![0; MAX_PB_CHROMA],
            cb1: vec![0; MAX_PB_CHROMA],
            cr1: vec![0; MAX_PB_CHROMA],
            tmp: vec![0; MC_TMP_LEN],
            edge: vec![P::zero(); MC_EDGE_LEN],
        }
    }
}
#[inline]
fn chroma_mv(mv: i16, shift: u32) -> i32 {
    (mv as i32 * 2) >> shift
}
#[inline]
fn ref_sample<P: Pixel>(plane: &[P], stride: usize, x: i32, y: i32, w: i32, h: i32) -> i32 {
    if w <= 0 || h <= 0 {
        return 0;
    }
    let cx = x.clamp(0, w - 1) as usize;
    let cy = y.clamp(0, h - 1) as usize;
    let idx = cy * stride + cx;
    if idx >= plane.len() {
        return 0;
    }
    plane[idx].to_i32()
}
#[inline(always)]
fn put_rows<P: Pixel>(
    plane: &mut Vec<P>,
    off: usize,
    stride: usize,
    w: usize,
    h: usize,
    mut f: impl FnMut(&mut [P], usize),
) {
    for j in 0..h {
        let start = off + j * stride;
        if start + w > plane.len() {
            break;
        }
        f(&mut plane[start..start + w], j);
    }
}
#[inline(always)]
fn put_weighted<P: Pixel>(
    plane: &mut Vec<P>,
    off: usize,
    stride: usize,
    pred: &[i16],
    (w, h): (usize, usize),
    (weight, round, shift, offset): (i32, i32, i32, i32),
    bit_depth: u8,
) {
    put_rows(plane, off, stride, w, h, |d, j| {
        for (o, &v) in d.iter_mut().zip(&pred[j * w..][..w]) {
            let v = v as i32;
            *o = P::from_i32_clamped(((v * weight + round) >> shift) + offset, bit_depth);
        }
    });
}
#[inline(always)]
fn mc_block<P: Pixel, const N: usize>(
    filters: &[[i16; N]],
    ref_plane: &[P],
    ref_stride: usize,
    ref_w: i32,
    ref_h: i32,
    pos: (i32, i32, usize, usize),
    w: usize,
    h: usize,
    bit_depth: u8,
    tmp: &mut [i16],
    edge: &mut [P],
    sink: &mut impl RowSink,
) {
    let (x_int, y_int, x_frac, y_frac) = pos;
    let (before, after) = ((N / 2 - 1) as i32, (N / 2) as i32);
    let (bx, ax) = if x_frac != 0 { (before, after) } else { (0, 0) };
    let (by, ay) = if y_frac != 0 { (before, after) } else { (0, 0) };
    let (src, src_stride, org) = ref_window(
        ref_plane,
        ref_stride,
        ref_w,
        ref_h,
        x_int - bx,
        y_int - by,
        w + (bx + ax) as usize,
        h + (by + ay) as usize,
        edge,
        bit_depth,
    );
    let hf = (x_frac != 0).then(|| &filters[x_frac]);
    let vf = (y_frac != 0).then(|| &filters[y_frac]);
    interp_block::<P, N>(src, src_stride, org, w, h, hf, vf, bit_depth, tmp, sink);
}
#[inline(always)]
fn interp_block<P: Pixel, const N: usize>(
    src: &[P],
    src_stride: usize,
    org: usize,
    w: usize,
    h: usize,
    hf: Option<&[i16; N]>,
    vf: Option<&[i16; N]>,
    bit_depth: u8,
    tmp: &mut [i16],
    sink: &mut impl RowSink,
) {
    let shift1 = (bit_depth as u32).saturating_sub(8);
    match (hf, vf) {
        (None, None) => {
            let shift3 = crate::media::video_coding::hevc::pixel::mc_shift(bit_depth) as u32;
            for j in 0..h {
                let s = &src[org + j * src_stride..][..w];
                for (o, &p) in sink.row(j, w).iter_mut().zip(s) {
                    *o = (p.to_i32() << shift3) as i16;
                }
                sink.done(j);
            }
        }
        (Some(f), None) => {
            for j in 0..h {
                let row = sink.row(j, w);
                filter_h(row, &src[org + j * src_stride..][..w + N - 1], f, shift1);
                sink.done(j);
            }
        }
        (None, Some(f)) => {
            for j in 0..h {
                let row = sink.row(j, w);
                filter_v_px(row, src, org + j * src_stride, src_stride, f, shift1);
                sink.done(j);
            }
        }
        (Some(fh), Some(fv)) => {
            debug_assert!(tmp.len() >= MC_TMP_LEN);
            for r in 0..h + N - 1 {
                filter_h(
                    &mut tmp[r * MAX_PB_SIZE..][..w],
                    &src[org + r * src_stride..][..w + N - 1],
                    fh,
                    shift1,
                );
            }
            for j in 0..h {
                let row = sink.row(j, w);
                filter_v_i16(row, tmp, j * MAX_PB_SIZE, MAX_PB_SIZE, fv, 6);
                sink.done(j);
            }
        }
    }
}
const MAX_FILTER_ABS_SUM: i32 = 112;
const _: () = assert!(MAX_FILTER_ABS_SUM * 255 <= i16::MAX as i32);
#[inline(always)]
fn filter_px<'a, P: Pixel, const N: usize>(
    out: &mut [i16],
    f: &[i16; N],
    shift: u32,
    src: impl Fn(usize) -> &'a [P],
) {
    let w = out.len();
    let rows: [&[P]; N] = std::array::from_fn(|k| &src(k)[..w]);
    let chunks = w / 8;
    if P::BITS == 8 {
        for c in 0..chunks {
            let mut acc = [0i16; 8];
            for (k, row) in rows.iter().enumerate() {
                let r: &[P; 8] = row[c * 8..c * 8 + 8].try_into().unwrap();
                for l in 0..8 {
                    acc[l] += f[k] * r[l].to_i32() as i16;
                }
            }
            let o: &mut [i16; 8] = (&mut out[c * 8..c * 8 + 8]).try_into().unwrap();
            for l in 0..8 {
                o[l] = acc[l] >> shift;
            }
        }
        for i in chunks * 8..w {
            let mut a = 0i16;
            for k in 0..N {
                a += f[k] * rows[k][i].to_i32() as i16;
            }
            out[i] = a >> shift;
        }
    } else {
        for c in 0..chunks {
            let mut acc = [0i32; 8];
            for (k, row) in rows.iter().enumerate() {
                let coef = f[k] as i32;
                let r: &[P; 8] = row[c * 8..c * 8 + 8].try_into().unwrap();
                for l in 0..8 {
                    acc[l] += coef * r[l].to_i32();
                }
            }
            let o: &mut [i16; 8] = (&mut out[c * 8..c * 8 + 8]).try_into().unwrap();
            for l in 0..8 {
                o[l] = (acc[l] >> shift) as i16;
            }
        }
        for i in chunks * 8..w {
            let mut a = 0i32;
            for k in 0..N {
                a += f[k] as i32 * rows[k][i].to_i32();
            }
            out[i] = (a >> shift) as i16;
        }
    }
}
#[inline(always)]
fn filter_h<P: Pixel, const N: usize>(out: &mut [i16], src: &[P], f: &[i16; N], shift: u32) {
    let w = out.len();
    filter_px(out, f, shift, |k| &src[k..k + w]);
}
#[inline(always)]
fn filter_v_px<P: Pixel, const N: usize>(
    out: &mut [i16],
    src: &[P],
    base: usize,
    stride: usize,
    f: &[i16; N],
    shift: u32,
) {
    let w = out.len();
    filter_px(out, f, shift, |k| &src[base + k * stride..][..w]);
}
#[inline(always)]
fn filter_v_i16<const N: usize>(
    out: &mut [i16],
    src: &[i16],
    base: usize,
    stride: usize,
    f: &[i16; N],
    shift: u32,
) {
    let w = out.len();
    let rows: [&[i16]; N] = std::array::from_fn(|k| &src[base + k * stride..][..w]);
    let chunks = w / 8;
    for c in 0..chunks {
        let mut acc = [0i32; 8];
        for (k, row) in rows.iter().enumerate() {
            let coef = f[k] as i32;
            let r: &[i16; 8] = row[c * 8..c * 8 + 8].try_into().unwrap();
            for l in 0..8 {
                acc[l] += coef * r[l] as i32;
            }
        }
        let o: &mut [i16; 8] = (&mut out[c * 8..c * 8 + 8]).try_into().unwrap();
        for l in 0..8 {
            o[l] = (acc[l] >> shift) as i16;
        }
    }
    for i in chunks * 8..w {
        let mut a = 0i32;
        for k in 0..N {
            a += f[k] as i32 * rows[k][i] as i32;
        }
        out[i] = (a >> shift) as i16;
    }
}
trait RowSink {
    fn row(&mut self, j: usize, w: usize) -> &mut [i16];
    fn done(&mut self, j: usize);
}
struct I16Sink<'a> {
    dst: &'a mut [i16],
    stride: usize,
}
impl RowSink for I16Sink<'_> {
    #[inline(always)]
    fn row(&mut self, j: usize, w: usize) -> &mut [i16] {
        &mut self.dst[j * self.stride..][..w]
    }
    #[inline(always)]
    fn done(&mut self, _j: usize) {}
}
struct PixelSink<'a, P: Pixel> {
    dst: &'a mut [P],
    stride: usize,
    offset: i32,
    shift: i32,
    bit_depth: u8,
    buf: [i16; MAX_PB_SIZE],
    w: usize,
}
impl<'a, P: Pixel> PixelSink<'a, P> {
    #[inline(always)]
    fn new(dst: &'a mut [P], stride: usize, offset: i32, shift: i32, bit_depth: u8) -> Self {
        Self {
            dst,
            stride,
            offset,
            shift,
            bit_depth,
            buf: [0; MAX_PB_SIZE],
            w: 0,
        }
    }
}
impl<P: Pixel> RowSink for PixelSink<'_, P> {
    #[inline(always)]
    fn row(&mut self, _j: usize, w: usize) -> &mut [i16] {
        self.w = w;
        &mut self.buf[..w]
    }
    #[inline(always)]
    fn done(&mut self, j: usize) {
        let start = j * self.stride;
        let (offset, shift, bd) = (self.offset, self.shift, self.bit_depth);
        if let Some(d) = self.dst.get_mut(start..start + self.w) {
            for (o, &v) in d.iter_mut().zip(&self.buf[..self.w]) {
                *o = P::from_i32_clamped((v as i32 + offset) >> shift, bd);
            }
        }
    }
}
#[inline(always)]
fn bi_average_row<P: Pixel>(
    dst: &mut [P],
    a: &[i16],
    b: &[i16],
    offset: i16,
    shift: u32,
    bit_depth: u8,
) {
    let max = ((1i32 << bit_depth) - 1) as i16;
    for ((o, &x), &y) in dst.iter_mut().zip(a).zip(b) {
        let v = x.saturating_add(y).saturating_add(offset) >> shift;
        *o = P::from_i32_clamped(v.clamp(0, max) as i32, bit_depth);
    }
}
#[inline(always)]
fn ref_rows(y0: u32, h: usize, mv_y: i16) -> usize {
    (y0 as i64 + h as i64 + (mv_y as i64 >> 2) + 8).max(1) as usize
}
#[inline(always)]
fn ref_plane<P: Pixel>(pic: &DecodedPicture, c: usize, rows: usize) -> &[P] {
    let rows = rows.clamp(1, pic.height as usize);
    let plane = &P::picture_planes(&pic.planes)[c];
    let (stride, rows) = if c == 0 {
        (pic.y_stride, rows)
    } else {
        (pic.uv_stride, rows.div_ceil(1 << pic.chroma_shift_h))
    };
    &plane[0..(rows * stride).min(plane.len())]
}
pub(crate) const MC_EDGE_STRIDE: usize = MAX_PB_SIZE + 7;
pub(crate) const MC_EDGE_LEN: usize = MC_EDGE_STRIDE * (MAX_PB_SIZE + 7);
#[inline]
fn ref_window<'a, P: Pixel>(
    ref_plane: &'a [P],
    ref_stride: usize,
    ref_w: i32,
    ref_h: i32,
    wx0: i32,
    wy0: i32,
    ww: usize,
    wh: usize,
    edge: &'a mut [P],
    bit_depth: u8,
) -> (&'a [P], usize, usize) {
    let inside = ww > 0
        && wh > 0
        && wx0 >= 0
        && wy0 >= 0
        && wx0 as i64 + ww as i64 <= ref_w as i64
        && wy0 as i64 + wh as i64 <= ref_h as i64
        && (wy0 as usize + wh - 1) * ref_stride + wx0 as usize + ww - 1 < ref_plane.len();
    if inside {
        return (
            ref_plane,
            ref_stride,
            wy0 as usize * ref_stride + wx0 as usize,
        );
    }
    debug_assert!(ww <= MC_EDGE_STRIDE && wh * MC_EDGE_STRIDE <= edge.len());
    for r in 0..wh {
        for c in 0..ww {
            edge[r * MC_EDGE_STRIDE + c] = P::from_i32_clamped(
                ref_sample(
                    ref_plane,
                    ref_stride,
                    wx0 + c as i32,
                    wy0 + r as i32,
                    ref_w,
                    ref_h,
                ),
                bit_depth,
            );
        }
    }
    (edge, MC_EDGE_STRIDE, 0)
}
pub fn mc_luma<P: Pixel>(
    dst: &mut [P],
    dst_stride: usize,
    ref_plane: &[P],
    ref_stride: usize,
    ref_w: i32,
    ref_h: i32,
    x0: i32,
    y0: i32,
    n_pb_w: usize,
    n_pb_h: usize,
    mv_x: i16,
    mv_y: i16,
    bit_depth: u8,
    tmp: &mut [i16],
    edge: &mut [P],
) {
    let x_frac = (mv_x & 3) as usize;
    let y_frac = (mv_y & 3) as usize;
    let x_int = x0 + (mv_x >> 2) as i32;
    let y_int = y0 + (mv_y >> 2) as i32;
    let shift = crate::media::video_coding::hevc::pixel::mc_shift(bit_depth) as i32;
    let offset = crate::media::video_coding::hevc::pixel::mc_offset(bit_depth);
    mc_block::<P, 8>(
        &QPEL_FILTER,
        ref_plane,
        ref_stride,
        ref_w,
        ref_h,
        (x_int, y_int, x_frac, y_frac),
        n_pb_w,
        n_pb_h,
        bit_depth,
        tmp,
        edge,
        &mut PixelSink::new(dst, dst_stride, offset, shift, bit_depth),
    );
}
pub fn mc_luma_i16<P: Pixel>(
    dst: &mut [i16],
    dst_stride: usize,
    ref_plane: &[P],
    ref_stride: usize,
    ref_w: i32,
    ref_h: i32,
    x0: i32,
    y0: i32,
    n_pb_w: usize,
    n_pb_h: usize,
    mv_x: i16,
    mv_y: i16,
    bit_depth: u8,
    tmp: &mut [i16],
    edge: &mut [P],
) {
    let x_frac = (mv_x & 3) as usize;
    let y_frac = (mv_y & 3) as usize;
    let x_int = x0 + (mv_x >> 2) as i32;
    let y_int = y0 + (mv_y >> 2) as i32;
    mc_block::<P, 8>(
        &QPEL_FILTER,
        ref_plane,
        ref_stride,
        ref_w,
        ref_h,
        (x_int, y_int, x_frac, y_frac),
        n_pb_w,
        n_pb_h,
        bit_depth,
        tmp,
        edge,
        &mut I16Sink {
            dst,
            stride: dst_stride,
        },
    );
}
pub fn mc_chroma_i16<P: Pixel>(
    dst: &mut [i16],
    dst_stride: usize,
    ref_plane: &[P],
    ref_stride: usize,
    ref_w: i32,
    ref_h: i32,
    x0: i32,
    y0: i32,
    n_pb_w: usize,
    n_pb_h: usize,
    mv_x: i32,
    mv_y: i32,
    bit_depth: u8,
    tmp: &mut [i16],
    edge: &mut [P],
) {
    let x_frac = (mv_x & 7) as usize;
    let y_frac = (mv_y & 7) as usize;
    let x_int = x0 + (mv_x >> 3);
    let y_int = y0 + (mv_y >> 3);
    mc_block::<P, 4>(
        &EPEL_FILTER,
        ref_plane,
        ref_stride,
        ref_w,
        ref_h,
        (x_int, y_int, x_frac, y_frac),
        n_pb_w,
        n_pb_h,
        bit_depth,
        tmp,
        edge,
        &mut I16Sink {
            dst,
            stride: dst_stride,
        },
    );
}
pub fn mc_chroma<P: Pixel>(
    dst: &mut [P],
    dst_stride: usize,
    ref_plane: &[P],
    ref_stride: usize,
    ref_w: i32,
    ref_h: i32,
    x0_c: i32,
    y0_c: i32,
    n_pb_w_c: usize,
    n_pb_h_c: usize,
    mv_x_c: i32,
    mv_y_c: i32,
    bit_depth: u8,
    tmp: &mut [i16],
    edge: &mut [P],
) {
    let x_frac = (mv_x_c & 7) as usize;
    let y_frac = (mv_y_c & 7) as usize;
    let x_int = x0_c + (mv_x_c >> 3);
    let y_int = y0_c + (mv_y_c >> 3);
    let shift = crate::media::video_coding::hevc::pixel::mc_shift(bit_depth) as i32;
    let offset = crate::media::video_coding::hevc::pixel::mc_offset(bit_depth);
    mc_block::<P, 4>(
        &EPEL_FILTER,
        ref_plane,
        ref_stride,
        ref_w,
        ref_h,
        (x_int, y_int, x_frac, y_frac),
        n_pb_w_c,
        n_pb_h_c,
        bit_depth,
        tmp,
        edge,
        &mut PixelSink::new(dst, dst_stride, offset, shift, bit_depth),
    );
}
pub fn motion_compensation_pu<P: Pixel>(
    state: &mut PictureState<P>,
    scratch: &mut McScratch<P>,
    ref_frames_l0: &[Arc<DecodedPicture>],
    ref_frames_l1: &[Arc<DecodedPicture>],
    x0: u32,
    y0: u32,
    n_pb_w: u32,
    n_pb_h: u32,
    weighted_pred_flag: bool,
    pred_weight_table: &crate::media::video_coding::hevc::slice::PredWeightTable,
) {
    let x_pu = (x0 >> state.log2_min_pu_size) as usize;
    let y_pu = (y0 >> state.log2_min_pu_size) as usize;
    let mvf = state.tab_mvf[y_pu * state.min_pu_width + x_pu];
    let McScratch {
        luma0,
        luma1,
        cb0,
        cr0,
        cb1,
        cr1,
        tmp,
        edge,
    } = scratch;
    if mvf.pred_flag == 0 {
        return;
    }
    let y_stride = state.y_stride;
    let uv_stride = state.uv_stride;
    let w = n_pb_w as usize;
    let h = n_pb_h as usize;
    let csw = state.chroma_shift_w;
    let csh = state.chroma_shift_h;
    let w_c = w >> csw;
    let h_c = h >> csh;
    let x0_c = (x0 >> csw) as i32;
    let y0_c = (y0 >> csh) as i32;
    let c_off = ((y0 >> csh) as usize) * uv_stride + ((x0 >> csw) as usize);
    let is_l0 = mvf.pred_flag & 1 != 0;
    let is_l1 = mvf.pred_flag & 2 != 0;
    let is_bi = is_l0 && is_l1;
    let bit_depth = state.bit_depth;
    let bit_depth_c = state.bit_depth_c;
    if is_bi {
        let pred_l0_y = &mut luma0[..];
        let pred_l1_y = &mut luma1[..];
        let pred_l0_u = &mut cb0[..];
        let pred_l0_v = &mut cr0[..];
        let pred_l1_u = &mut cb1[..];
        let pred_l1_v = &mut cr1[..];
        let l0_idx = mvf.ref_idx[0] as usize;
        if l0_idx >= ref_frames_l0.len() {
            return;
        }
        let ref_pic_l0 = &ref_frames_l0[l0_idx];
        {
            let rw = ref_pic_l0.width as i32;
            let rh = ref_pic_l0.height as i32;
            let rs = ref_pic_l0.y_stride;
            mc_luma_i16::<P>(
                pred_l0_y,
                w,
                ref_plane::<P>(ref_pic_l0, 0, ref_rows(y0, h, mvf.mv[0].y)),
                rs,
                rw,
                rh,
                x0 as i32,
                y0 as i32,
                w,
                h,
                mvf.mv[0].x,
                mvf.mv[0].y,
                bit_depth,
                &mut tmp[..],
                &mut edge[..],
            );
            let rw_c = (ref_pic_l0.width >> csw) as i32;
            let rh_c = (ref_pic_l0.height >> csh) as i32;
            let rs_c = ref_pic_l0.uv_stride;
            let mv_x_c = chroma_mv(mvf.mv[0].x, csw);
            let mv_y_c = chroma_mv(mvf.mv[0].y, csh);
            mc_chroma_i16::<P>(
                pred_l0_u,
                w_c,
                ref_plane::<P>(ref_pic_l0, 1, ref_rows(y0, h, mvf.mv[0].y)),
                rs_c,
                rw_c,
                rh_c,
                x0_c,
                y0_c,
                w_c,
                h_c,
                mv_x_c,
                mv_y_c,
                bit_depth_c,
                &mut tmp[..],
                &mut edge[..],
            );
            mc_chroma_i16::<P>(
                pred_l0_v,
                w_c,
                ref_plane::<P>(ref_pic_l0, 2, ref_rows(y0, h, mvf.mv[0].y)),
                rs_c,
                rw_c,
                rh_c,
                x0_c,
                y0_c,
                w_c,
                h_c,
                mv_x_c,
                mv_y_c,
                bit_depth_c,
                &mut tmp[..],
                &mut edge[..],
            );
        }
        let l1_idx = mvf.ref_idx[1] as usize;
        if l1_idx >= ref_frames_l1.len() {
            return;
        }
        let ref_pic_l1 = &ref_frames_l1[l1_idx];
        {
            let rw = ref_pic_l1.width as i32;
            let rh = ref_pic_l1.height as i32;
            let rs = ref_pic_l1.y_stride;
            mc_luma_i16::<P>(
                pred_l1_y,
                w,
                ref_plane::<P>(ref_pic_l1, 0, ref_rows(y0, h, mvf.mv[1].y)),
                rs,
                rw,
                rh,
                x0 as i32,
                y0 as i32,
                w,
                h,
                mvf.mv[1].x,
                mvf.mv[1].y,
                bit_depth,
                &mut tmp[..],
                &mut edge[..],
            );
            let rw_c = (ref_pic_l1.width >> csw) as i32;
            let rh_c = (ref_pic_l1.height >> csh) as i32;
            let rs_c = ref_pic_l1.uv_stride;
            let mv_x_c = chroma_mv(mvf.mv[1].x, csw);
            let mv_y_c = chroma_mv(mvf.mv[1].y, csh);
            mc_chroma_i16::<P>(
                pred_l1_u,
                w_c,
                ref_plane::<P>(ref_pic_l1, 1, ref_rows(y0, h, mvf.mv[1].y)),
                rs_c,
                rw_c,
                rh_c,
                x0_c,
                y0_c,
                w_c,
                h_c,
                mv_x_c,
                mv_y_c,
                bit_depth_c,
                &mut tmp[..],
                &mut edge[..],
            );
            mc_chroma_i16::<P>(
                pred_l1_v,
                w_c,
                ref_plane::<P>(ref_pic_l1, 2, ref_rows(y0, h, mvf.mv[1].y)),
                rs_c,
                rw_c,
                rh_c,
                x0_c,
                y0_c,
                w_c,
                h_c,
                mv_x_c,
                mv_y_c,
                bit_depth_c,
                &mut tmp[..],
                &mut edge[..],
            );
        }
        let y_off = (y0 as usize) * y_stride + (x0 as usize);
        let wt = pred_weight_table;
        let plane_weights = |c: usize| -> (i32, i32, i32, i32, i32) {
            let bd = if c == 0 { bit_depth } else { bit_depth_c };
            let ofs = if wt.high_precision_offsets {
                1
            } else {
                1i32 << (bd as i32 - 8)
            };
            let mc_sh = crate::media::video_coding::hevc::pixel::mc_shift(bd) as i32;
            if c == 0 {
                (
                    wt.luma_weight_l0[l0_idx] as i32,
                    wt.luma_weight_l1[l1_idx] as i32,
                    wt.luma_offset_l0[l0_idx] as i32 * ofs,
                    wt.luma_offset_l1[l1_idx] as i32 * ofs,
                    wt.luma_log2_weight_denom as i32 + mc_sh,
                )
            } else {
                let k = c - 1;
                (
                    wt.chroma_weight_l0[l0_idx][k] as i32,
                    wt.chroma_weight_l1[l1_idx][k] as i32,
                    wt.chroma_offset_l0[l0_idx][k] as i32 * ofs,
                    wt.chroma_offset_l1[l1_idx][k] as i32 * ofs,
                    wt.chroma_log2_weight_denom as i32 + mc_sh,
                )
            }
        };
        let bi = |plane: &mut Vec<P>, c: usize, off, stride, a: &[i16], b: &[i16], w, h| {
            let bit_depth = if c == 0 { bit_depth } else { bit_depth_c };
            let bi_shift = crate::media::video_coding::hevc::pixel::bipred_shift(bit_depth) as i32;
            let bi_offset = crate::media::video_coding::hevc::pixel::bipred_offset(bit_depth);
            if weighted_pred_flag {
                let (w0, w1, o0, o1, log2wd) = plane_weights(c);
                let round = (o0 + o1 + 1) << log2wd;
                put_rows(plane, off, stride, w, h, |d, j| {
                    let (a, b) = (&a[j * w..][..w], &b[j * w..][..w]);
                    for ((o, &x), &y) in d.iter_mut().zip(a).zip(b) {
                        let (x, y) = (x as i32, y as i32);
                        *o = P::from_i32_clamped(
                            (x * w0 + y * w1 + round) >> (log2wd + 1),
                            bit_depth,
                        );
                    }
                })
            } else {
                put_rows(plane, off, stride, w, h, |d, j| {
                    bi_average_row(
                        d,
                        &a[j * w..][..w],
                        &b[j * w..][..w],
                        bi_offset as i16,
                        bi_shift as u32,
                        bit_depth,
                    );
                })
            }
        };
        bi(
            &mut state.y_plane,
            0,
            y_off,
            y_stride,
            pred_l0_y,
            pred_l1_y,
            w,
            h,
        );
        bi(
            &mut state.u_plane,
            1,
            c_off,
            uv_stride,
            pred_l0_u,
            pred_l1_u,
            w_c,
            h_c,
        );
        bi(
            &mut state.v_plane,
            2,
            c_off,
            uv_stride,
            pred_l0_v,
            pred_l1_v,
            w_c,
            h_c,
        );
    } else {
        let (ref_list, mv, ref_idx, use_l0) = if is_l0 {
            let idx = mvf.ref_idx[0] as usize;
            if idx >= ref_frames_l0.len() {
                return; // malformed stream — ref index out of bounds
            }
            (&ref_frames_l0[idx], mvf.mv[0], idx, true)
        } else {
            let idx = mvf.ref_idx[1] as usize;
            if idx >= ref_frames_l1.len() {
                return;
            }
            (
                &ref_frames_l1[idx],
                mvf.mv[1],
                mvf.ref_idx[1] as usize,
                false,
            )
        };
        if !weighted_pred_flag {
            let row_exact = state.row_exact;
            let ref_y = ref_plane::<P>(ref_list, 0, ref_rows(y0, h, mv.y));
            let ref_u = ref_plane::<P>(ref_list, 1, ref_rows(y0, h, mv.y));
            let ref_v = ref_plane::<P>(ref_list, 2, ref_rows(y0, h, mv.y));
            let y_off = (y0 as usize) * y_stride + (x0 as usize);
            crate::media::video_coding::hevc::cu_tree::with_block(
                &mut state.y_plane,
                &mut state.block_buf,
                row_exact,
                y_off,
                y_stride,
                (w, h),
                |dst, dst_stride| {
                    mc_luma::<P>(
                        dst,
                        dst_stride,
                        ref_y,
                        ref_list.y_stride,
                        ref_list.width as i32,
                        ref_list.height as i32,
                        x0 as i32,
                        y0 as i32,
                        w,
                        h,
                        mv.x,
                        mv.y,
                        bit_depth,
                        &mut tmp[..],
                        &mut edge[..],
                    )
                },
            );
            let ref_w_c = (ref_list.width >> csw) as i32;
            let ref_h_c = (ref_list.height >> csh) as i32;
            let ref_uv_stride = ref_list.uv_stride;
            let mv_x_c = chroma_mv(mv.x, csw);
            let mv_y_c = chroma_mv(mv.y, csh);
            crate::media::video_coding::hevc::cu_tree::with_block(
                &mut state.u_plane,
                &mut state.block_buf,
                row_exact,
                c_off,
                uv_stride,
                (w_c, h_c),
                |dst, dst_stride| {
                    mc_chroma::<P>(
                        dst,
                        dst_stride,
                        ref_u,
                        ref_uv_stride,
                        ref_w_c,
                        ref_h_c,
                        x0_c,
                        y0_c,
                        w_c,
                        h_c,
                        mv_x_c,
                        mv_y_c,
                        bit_depth_c,
                        &mut tmp[..],
                        &mut edge[..],
                    )
                },
            );
            crate::media::video_coding::hevc::cu_tree::with_block(
                &mut state.v_plane,
                &mut state.block_buf,
                row_exact,
                c_off,
                uv_stride,
                (w_c, h_c),
                |dst, dst_stride| {
                    mc_chroma::<P>(
                        dst,
                        dst_stride,
                        ref_v,
                        ref_uv_stride,
                        ref_w_c,
                        ref_h_c,
                        x0_c,
                        y0_c,
                        w_c,
                        h_c,
                        mv_x_c,
                        mv_y_c,
                        bit_depth_c,
                        &mut tmp[..],
                        &mut edge[..],
                    )
                },
            );
        } else {
            let wt = pred_weight_table;
            let scale = |bd: u8| {
                if wt.high_precision_offsets {
                    1
                } else {
                    1i32 << (bd as i32 - 8)
                }
            };
            let (ofs, ofs_c) = (scale(bit_depth), scale(bit_depth_c));
            let (luma_w, luma_o, chroma_w, chroma_o, luma_denom, chroma_denom) = if use_l0 {
                (
                    wt.luma_weight_l0[ref_idx] as i32,
                    wt.luma_offset_l0[ref_idx] as i32,
                    wt.chroma_weight_l0[ref_idx],
                    wt.chroma_offset_l0[ref_idx],
                    wt.luma_log2_weight_denom,
                    wt.chroma_log2_weight_denom,
                )
            } else {
                (
                    wt.luma_weight_l1[ref_idx] as i32,
                    wt.luma_offset_l1[ref_idx] as i32,
                    wt.chroma_weight_l1[ref_idx],
                    wt.chroma_offset_l1[ref_idx],
                    wt.luma_log2_weight_denom,
                    wt.chroma_log2_weight_denom,
                )
            };
            let pred_y = &mut luma0[..];
            mc_luma_i16::<P>(
                pred_y,
                w,
                ref_plane::<P>(ref_list, 0, ref_rows(y0, h, mv.y)),
                ref_list.y_stride,
                ref_list.width as i32,
                ref_list.height as i32,
                x0 as i32,
                y0 as i32,
                w,
                h,
                mv.x,
                mv.y,
                bit_depth,
                &mut tmp[..],
                &mut edge[..],
            );
            let mc_sh = crate::media::video_coding::hevc::pixel::mc_shift(bit_depth) as i32;
            let shift = mc_sh + luma_denom as i32;
            let round = if shift > 0 { 1i32 << (shift - 1) } else { 0 };
            let y_off = (y0 as usize) * y_stride + (x0 as usize);
            put_weighted(
                &mut state.y_plane,
                y_off,
                y_stride,
                pred_y,
                (w, h),
                (luma_w, round, shift, luma_o * ofs),
                bit_depth,
            );
            let ref_w_c = (ref_list.width >> csw) as i32;
            let ref_h_c = (ref_list.height >> csh) as i32;
            let ref_uv_stride = ref_list.uv_stride;
            let mv_x_c = chroma_mv(mv.x, csw);
            let mv_y_c = chroma_mv(mv.y, csh);
            let c_shift = crate::media::video_coding::hevc::pixel::mc_shift(bit_depth_c) as i32
                + chroma_denom as i32;
            let c_round = if c_shift > 0 {
                1i32 << (c_shift - 1)
            } else {
                0
            };
            let pred_u = &mut cb0[..];
            let pred_v = &mut cr0[..];
            mc_chroma_i16::<P>(
                pred_u,
                w_c,
                ref_plane::<P>(ref_list, 1, ref_rows(y0, h, mv.y)),
                ref_uv_stride,
                ref_w_c,
                ref_h_c,
                x0_c,
                y0_c,
                w_c,
                h_c,
                mv_x_c,
                mv_y_c,
                bit_depth_c,
                &mut tmp[..],
                &mut edge[..],
            );
            mc_chroma_i16::<P>(
                pred_v,
                w_c,
                ref_plane::<P>(ref_list, 2, ref_rows(y0, h, mv.y)),
                ref_uv_stride,
                ref_w_c,
                ref_h_c,
                x0_c,
                y0_c,
                w_c,
                h_c,
                mv_x_c,
                mv_y_c,
                bit_depth_c,
                &mut tmp[..],
                &mut edge[..],
            );
            for (plane, pred, c) in [
                (&mut state.u_plane, &*pred_u, 0),
                (&mut state.v_plane, &*pred_v, 1),
            ] {
                put_weighted(
                    plane,
                    c_off,
                    uv_stride,
                    pred,
                    (w_c, h_c),
                    (
                        chroma_w[c] as i32,
                        c_round,
                        c_shift,
                        chroma_o[c] as i32 * ofs_c,
                    ),
                    bit_depth_c,
                );
            }
        }
    }
}
pub fn motion_compensation_cu<P: Pixel>(
    state: &mut PictureState<P>,
    ref_frames_l0: &[Arc<DecodedPicture>],
    ref_frames_l1: &[Arc<DecodedPicture>],
    x0: u32,
    y0: u32,
    cb_size: u32,
    part_mode: crate::media::video_coding::hevc::cu_tree::PartMode,
    weighted_pred_flag: bool,
    pred_weight_table: &crate::media::video_coding::hevc::slice::PredWeightTable,
) {
    use crate::media::video_coding::hevc::cu_tree::PartMode;
    let mut scratch = std::mem::take(&mut state.mc_scratch);
    macro_rules! mc_pu {
        ($x:expr, $y:expr, $w:expr, $h:expr) => {
            motion_compensation_pu(
                state,
                &mut scratch,
                ref_frames_l0,
                ref_frames_l1,
                $x,
                $y,
                $w,
                $h,
                weighted_pred_flag,
                pred_weight_table,
            )
        };
    }
    match part_mode {
        PartMode::Part2Nx2N => {
            mc_pu!(x0, y0, cb_size, cb_size);
        }
        PartMode::Part2NxN => {
            let half = cb_size / 2;
            mc_pu!(x0, y0, cb_size, half);
            mc_pu!(x0, y0 + half, cb_size, half);
        }
        PartMode::PartNx2N => {
            let half = cb_size / 2;
            mc_pu!(x0, y0, half, cb_size);
            mc_pu!(x0 + half, y0, half, cb_size);
        }
        PartMode::Part2NxnU => {
            let q = cb_size / 4;
            mc_pu!(x0, y0, cb_size, q);
            mc_pu!(x0, y0 + q, cb_size, cb_size - q);
        }
        PartMode::Part2NxnD => {
            let tq = cb_size * 3 / 4;
            mc_pu!(x0, y0, cb_size, tq);
            mc_pu!(x0, y0 + tq, cb_size, cb_size - tq);
        }
        PartMode::PartnLx2N => {
            let q = cb_size / 4;
            mc_pu!(x0, y0, q, cb_size);
            mc_pu!(x0 + q, y0, cb_size - q, cb_size);
        }
        PartMode::PartnRx2N => {
            let tq = cb_size * 3 / 4;
            mc_pu!(x0, y0, tq, cb_size);
            mc_pu!(x0 + tq, y0, cb_size - tq, cb_size);
        }
        PartMode::PartNxN => {
            let half = cb_size / 2;
            for pi in 0..2u32 {
                for pj in 0..2u32 {
                    mc_pu!(x0 + pj * half, y0 + pi * half, half, half);
                }
            }
        }
    }
    state.mc_scratch = scratch;
}
