// Adapted from oxideav-mpeg4video 0.1.12 for decoding (see SOURCE.json).
use crate::media::video_coding::mpeg4::half_sample::ReferenceVop;
use crate::media::video_coding::mpeg4::sample::Sample;
trait QpelSource {
    type Px: Sample;
    fn fetch(&self, x: i32, y: i32) -> Self::Px;
    #[inline]
    fn row_run(&self, _x: i32, _y: i32, _len: usize) -> Option<&[Self::Px]> {
        None
    }
}
impl<P: Sample> QpelSource for ReferenceVop<'_, P> {
    type Px = P;
    #[inline]
    fn fetch(&self, x: i32, y: i32) -> P {
        self.fetch_clamped(x, y)
    }
    #[inline]
    fn row_run(&self, x: i32, y: i32, len: usize) -> Option<&[P]> {
        ReferenceVop::row_run(self, x, y, len)
    }
}
#[derive(Debug, Clone, Copy)]
pub struct FieldRefView<'a, 'b, P: Sample = u8> {
    vop: &'b ReferenceVop<'a, P>,
    field_y0: i32,
}
impl<'a, 'b, P: Sample> FieldRefView<'a, 'b, P> {
    #[inline]
    pub fn new(vop: &'b ReferenceVop<'a, P>, field_y0: i32) -> Self {
        Self {
            vop,
            field_y0: field_y0 & 1,
        }
    }
}
impl<P: Sample> QpelSource for FieldRefView<'_, '_, P> {
    type Px = P;
    #[inline]
    fn fetch(&self, x: i32, y_field: i32) -> P {
        let frame_y = self.field_y0 + 2 * y_field;
        self.vop.fetch_clamped(x, frame_y)
    }
    #[inline]
    fn row_run(&self, x: i32, y_field: i32, len: usize) -> Option<&[P]> {
        self.vop.row_run(x, self.field_y0 + 2 * y_field, len)
    }
}
#[inline]
pub const fn field_mvy_to_field_grid(mvy_frame: i32) -> i32 {
    mvy_frame >> 1
}
pub const QPEL_FIR_C: [i32; 4] = [160, -48, 24, -8];
#[inline]
pub const fn split_quarter_pel(mv: i32) -> (i32, u8) {
    let integer = mv >> 2;
    let qfrac = (mv & 3) as u8;
    (integer, qfrac)
}
#[inline]
pub fn fir_8tap_clip_any<P: Sample>(s: &[P; 8], rounding_control: u8, bits_per_pixel: u32) -> P {
    let rc = (rounding_control & 1) as i32;
    let c = QPEL_FIR_C;
    let acc: i32 = c[0] * (s[3].working() + s[4].working())
        + c[1] * (s[2].working() + s[5].working())
        + c[2] * (s[1].working() + s[6].working())
        + c[3] * (s[0].working() + s[7].working());
    let v = (acc + 128 - rc) / 256;
    let max = (1i32 << bits_per_pixel) - 1;
    P::narrow(v.clamp(0, max))
}
#[inline]
fn horiz_taps<S: QpelSource>(vop: &S, int_x: i32, int_y: i32) -> [S::Px; 8] {
    let mut out = [<S::Px as Sample>::ZERO; 8];
    for (k, dx) in (-3i32..=4).enumerate() {
        out[k] = vop.fetch(int_x + dx, int_y);
    }
    out
}
#[inline]
fn vert_taps<S: QpelSource>(vop: &S, int_x: i32, int_y: i32) -> [S::Px; 8] {
    let mut out = [<S::Px as Sample>::ZERO; 8];
    for (k, dy) in (-3i32..=4).enumerate() {
        out[k] = vop.fetch(int_x, int_y + dy);
    }
    out
}
#[inline]
fn half_pel_b_src<S: QpelSource>(
    vop: &S,
    int_x: i32,
    int_y: i32,
    rounding_control: u8,
    bits_per_pixel: u32,
) -> S::Px {
    let taps = horiz_taps(vop, int_x, int_y);
    fir_8tap_clip_any(&taps, rounding_control, bits_per_pixel)
}
#[inline]
fn half_pel_c_src<S: QpelSource>(
    vop: &S,
    int_x: i32,
    int_y: i32,
    rounding_control: u8,
    bits_per_pixel: u32,
) -> S::Px {
    let taps = vert_taps(vop, int_x, int_y);
    fir_8tap_clip_any(&taps, rounding_control, bits_per_pixel)
}
#[inline]
fn half_pel_d_src<S: QpelSource>(
    vop: &S,
    int_x: i32,
    int_y: i32,
    rounding_control: u8,
    bits_per_pixel: u32,
) -> S::Px {
    let mut col = [<S::Px as Sample>::ZERO; 8];
    for (k, dy) in (-3i32..=4).enumerate() {
        col[k] = half_pel_b_src(vop, int_x, int_y + dy, rounding_control, bits_per_pixel);
    }
    fir_8tap_clip_any(&col, rounding_control, bits_per_pixel)
}
#[inline]
fn bilinear<P: Sample>(x: P, y: P, rounding_control: u8, bits_per_pixel: u32) -> P {
    let rc = i32::from(rounding_control & 1);
    let v = (x.working() + y.working() + 1 - rc) / 2;
    let max = (1i32 << bits_per_pixel) - 1;
    P::narrow(v.min(max))
}
#[inline]

fn interpolate_quarter_pixel_src<S: QpelSource>(
    vop: &S,
    int_x: i32,
    int_y: i32,
    qfrac_x: u8,
    qfrac_y: u8,
    rounding_control: u8,
    bits_per_pixel: u32,
) -> S::Px {
    let rc = rounding_control & 1;
    let bpp = bits_per_pixel;
    let qx = qfrac_x & 3;
    let qy = qfrac_y & 3;
    match (qx, qy) {
        (0, 0) => vop.fetch(int_x, int_y),
        (1, 0) => {
            let a = vop.fetch(int_x, int_y);
            let b = half_pel_b_src(vop, int_x, int_y, rc, bpp);
            bilinear(a, b, rc, bpp)
        }
        (2, 0) => half_pel_b_src(vop, int_x, int_y, rc, bpp),
        (3, 0) => {
            let a = vop.fetch(int_x + 1, int_y);
            let b = half_pel_b_src(vop, int_x, int_y, rc, bpp);
            bilinear(b, a, rc, bpp)
        }
        (0, 1) => {
            let a = vop.fetch(int_x, int_y);
            let c = half_pel_c_src(vop, int_x, int_y, rc, bpp);
            bilinear(a, c, rc, bpp)
        }
        (1, 1) => {
            let e_top = {
                let a = vop.fetch(int_x, int_y);
                let b = half_pel_b_src(vop, int_x, int_y, rc, bpp);
                bilinear(a, b, rc, bpp)
            };
            let k = compute_k(vop, int_x, int_y, rc, bpp);
            bilinear(e_top, k, rc, bpp)
        }
        (2, 1) => {
            let b = half_pel_b_src(vop, int_x, int_y, rc, bpp);
            let d = half_pel_d_src(vop, int_x, int_y, rc, bpp);
            bilinear(b, d, rc, bpp)
        }
        (3, 1) => {
            let f_top = {
                let a = vop.fetch(int_x + 1, int_y);
                let b = half_pel_b_src(vop, int_x, int_y, rc, bpp);
                bilinear(b, a, rc, bpp)
            };
            let l = compute_l(vop, int_x, int_y, rc, bpp);
            bilinear(l, f_top, rc, bpp)
        }
        (0, 2) => half_pel_c_src(vop, int_x, int_y, rc, bpp),
        (1, 2) => compute_k(vop, int_x, int_y, rc, bpp),
        (2, 2) => half_pel_d_src(vop, int_x, int_y, rc, bpp),
        (3, 2) => compute_l(vop, int_x, int_y, rc, bpp),
        (0, 3) => {
            let a = vop.fetch(int_x, int_y + 1);
            let c = half_pel_c_src(vop, int_x, int_y, rc, bpp);
            bilinear(c, a, rc, bpp)
        }
        (1, 3) => {
            let e_bot = {
                let a = vop.fetch(int_x, int_y + 1);
                let b = half_pel_b_src(vop, int_x, int_y + 1, rc, bpp);
                bilinear(a, b, rc, bpp)
            };
            let k = compute_k(vop, int_x, int_y, rc, bpp);
            bilinear(k, e_bot, rc, bpp)
        }
        (2, 3) => {
            let b_bot = half_pel_b_src(vop, int_x, int_y + 1, rc, bpp);
            let d = half_pel_d_src(vop, int_x, int_y, rc, bpp);
            bilinear(d, b_bot, rc, bpp)
        }
        (3, 3) => {
            let f_bot = {
                let a = vop.fetch(int_x + 1, int_y + 1);
                let b = half_pel_b_src(vop, int_x, int_y + 1, rc, bpp);
                bilinear(b, a, rc, bpp)
            };
            let l = compute_l(vop, int_x, int_y, rc, bpp);
            bilinear(l, f_bot, rc, bpp)
        }
        _ => unreachable!("qfrac masked to 2 bits"),
    }
}
fn compute_k<S: QpelSource>(vop: &S, int_x: i32, int_y: i32, rc: u8, bpp: u32) -> S::Px {
    let mut col = [<S::Px as Sample>::ZERO; 8];
    for (k, dy) in (-3i32..=4).enumerate() {
        let a = vop.fetch(int_x, int_y + dy);
        let b = half_pel_b_src(vop, int_x, int_y + dy, rc, bpp);
        col[k] = bilinear(a, b, rc, bpp);
    }
    fir_8tap_clip_any(&col, rc, bpp)
}
fn compute_l<S: QpelSource>(vop: &S, int_x: i32, int_y: i32, rc: u8, bpp: u32) -> S::Px {
    let mut col = [<S::Px as Sample>::ZERO; 8];
    for (k, dy) in (-3i32..=4).enumerate() {
        let b = half_pel_b_src(vop, int_x, int_y + dy, rc, bpp);
        let a = vop.fetch(int_x + 1, int_y + dy);
        col[k] = bilinear(b, a, rc, bpp);
    }
    fir_8tap_clip_any(&col, rc, bpp)
}
struct MirroredRefBlock<P: Sample> {
    data: Vec<P>,
    w: i32,
    h: i32,
}
impl<P: Sample> MirroredRefBlock<P> {
    fn read<S: QpelSource<Px = P>>(src: &S, x0: i32, y0: i32, w: usize, h: usize) -> Self {
        let mut data = vec![P::ZERO; w * h];
        for (j, row) in data.chunks_exact_mut(w).enumerate() {
            for (i, px) in row.iter_mut().enumerate() {
                *px = src.fetch(x0 + i as i32, y0 + j as i32);
            }
        }
        Self {
            data,
            w: w as i32,
            h: h as i32,
        }
    }
}
#[inline]
const fn mirror_index(t: i32, size: i32) -> i32 {
    if t < 0 {
        -t - 1
    } else if t >= size {
        2 * size - 1 - t
    } else {
        t
    }
}
impl<P: Sample> QpelSource for MirroredRefBlock<P> {
    type Px = P;
    #[inline]
    fn fetch(&self, x: i32, y: i32) -> P {
        let mx = mirror_index(x, self.w);
        let my = mirror_index(y, self.h);
        self.data[(my * self.w + mx) as usize]
    }
}
#[inline]
fn fir_rows<P: Sample>(
    taps: &[&[P; CASCADE_MAX_SIDE]; 8],
    rounding_control: u8,
    bits_per_pixel: u32,
    out: &mut [P; CASCADE_MAX_SIDE],
) {
    let rc = i32::from(rounding_control & 1);
    let c = QPEL_FIR_C;
    let max = (1i32 << bits_per_pixel) - 1;
    for i in 0..CASCADE_MAX_SIDE {
        let acc = c[0] * (taps[3][i].working() + taps[4][i].working())
            + c[1] * (taps[2][i].working() + taps[5][i].working())
            + c[2] * (taps[1][i].working() + taps[6][i].working())
            + c[3] * (taps[0][i].working() + taps[7][i].working());
        out[i] = P::narrow(((acc + 128 - rc) / 256).clamp(0, max));
    }
}
const CASCADE_MAX_SIDE: usize = 16;

fn cascade_block<S: QpelSource>(
    src: &S,
    x0: i32,
    y0: i32,
    w: usize,
    h: usize,
    qfx: u8,
    qfy: u8,
    rc: u8,
    bpp: u32,
    out: &mut [S::Px],
) {
    debug_assert!((1..=CASCADE_MAX_SIDE).contains(&w) && (1..=CASCADE_MAX_SIDE).contains(&h));
    if qfx & 3 == 0 && qfy & 3 == 0 {
        for (j, dst) in out.chunks_exact_mut(w).take(h).enumerate() {
            let y = y0 + j as i32;
            match src.row_run(x0, y, w) {
                Some(run) => dst.copy_from_slice(run),
                None => {
                    for (i, d) in dst.iter_mut().enumerate() {
                        *d = src.fetch(x0 + i as i32, y);
                    }
                }
            }
        }
        return;
    }
    let (w1, h1) = (w + 1, h + 1);
    let mut stage = [[<S::Px as Sample>::ZERO; CASCADE_MAX_SIDE]; CASCADE_MAX_SIDE + 1];
    let mut ext = [<S::Px as Sample>::ZERO; CASCADE_MAX_SIDE + 1 + 6];
    for (r, stage_row) in stage.iter_mut().enumerate().take(h1) {
        let y = y0 + r as i32;
        match src.row_run(x0, y, w1) {
            Some(run) => ext[3..3 + w1].copy_from_slice(run),
            None => {
                for (i, e) in ext[3..3 + w1].iter_mut().enumerate() {
                    *e = src.fetch(x0 + i as i32, y);
                }
            }
        }
        for k in 0..3 {
            ext[2 - k] = ext[3 + k];
            ext[3 + w1 + k] = ext[3 + w1 - 1 - k];
        }
        let mut half = [<S::Px as Sample>::ZERO; CASCADE_MAX_SIDE];
        if qfx & 3 != 0 {
            let taps: [&[S::Px; CASCADE_MAX_SIDE]; 8] = core::array::from_fn(|k| {
                ext[k..k + CASCADE_MAX_SIDE]
                    .try_into()
                    .expect("sixteen samples")
            });
            fir_rows(&taps, rc, bpp, &mut half);
        }
        match qfx & 3 {
            0 => stage_row.copy_from_slice(&ext[3..3 + CASCADE_MAX_SIDE]),
            1 => {
                for (i, t) in stage_row.iter_mut().enumerate() {
                    *t = bilinear(ext[i + 3], half[i], rc, bpp);
                }
            }
            2 => *stage_row = half,
            _ => {
                for (i, t) in stage_row.iter_mut().enumerate() {
                    *t = bilinear(half[i], ext[i + 4], rc, bpp);
                }
            }
        }
    }
    let qfy = qfy & 3;
    for (j, dst) in out.chunks_exact_mut(w).take(h).enumerate() {
        if qfy == 0 {
            dst.copy_from_slice(&stage[j][..w]);
            continue;
        }
        let rows: [&[S::Px; CASCADE_MAX_SIDE]; 8] = core::array::from_fn(|k| {
            &stage[mirror_index(j as i32 + k as i32 - 3, h1 as i32) as usize]
        });
        let mut line = [<S::Px as Sample>::ZERO; CASCADE_MAX_SIDE];
        fir_rows(&rows, rc, bpp, &mut line);
        match qfy {
            1 => {
                for (i, v) in line.iter_mut().enumerate() {
                    *v = bilinear(stage[j][i], *v, rc, bpp);
                }
            }
            2 => {}
            _ => {
                for (i, v) in line.iter_mut().enumerate() {
                    *v = bilinear(*v, stage[j + 1][i], rc, bpp);
                }
            }
        }
        dst.copy_from_slice(&line[..w]);
    }
}

pub fn interpolate_block_qpel_into_any<P: Sample>(
    vop: &ReferenceVop<'_, P>,
    mv_x: i32,
    mv_y: i32,
    origin_x: i32,
    origin_y: i32,
    block_w: usize,
    block_h: usize,
    vop_rounding_type: u8,
    bits_per_pixel: u32,
    out: &mut [P],
) {
    assert!(
        out.len() >= block_w * block_h,
        "interpolate_block_qpel_into: output buffer too small ({} < {} * {})",
        out.len(),
        block_w,
        block_h,
    );
    let (mvx_int, qfx) = split_quarter_pel(mv_x);
    let (mvy_int, qfy) = split_quarter_pel(mv_y);
    let rc = vop_rounding_type & 1;
    if (1..=CASCADE_MAX_SIDE).contains(&block_w) && (1..=CASCADE_MAX_SIDE).contains(&block_h) {
        cascade_block(
            vop,
            origin_x + mvx_int,
            origin_y + mvy_int,
            block_w,
            block_h,
            qfx,
            qfy,
            rc,
            bits_per_pixel,
            out,
        );
        return;
    }
    let block = MirroredRefBlock::read(
        vop,
        origin_x + mvx_int,
        origin_y + mvy_int,
        block_w + 1,
        block_h + 1,
    );
    for j in 0..block_h {
        for i in 0..block_w {
            out[j * block_w + i] = interpolate_quarter_pixel_src(
                &block,
                i as i32,
                j as i32,
                qfx,
                qfy,
                rc,
                bits_per_pixel,
            );
        }
    }
}

pub fn interpolate_block_qpel_field_into_any<P: Sample>(
    vop: &ReferenceVop<'_, P>,
    mv_x: i32,
    mv_y: i32,
    origin_x: i32,
    origin_y: i32,
    block_w: usize,
    block_h: usize,
    ref_field_y0: i32,
    vop_rounding_type: u8,
    bits_per_pixel: u32,
    out: &mut [P],
) {
    assert!(
        out.len() >= block_w * block_h,
        "interpolate_block_qpel_field_into: output buffer too small ({} < {} * {})",
        out.len(),
        block_w,
        block_h,
    );
    let field = FieldRefView::new(vop, ref_field_y0);
    let mv_y_field = field_mvy_to_field_grid(mv_y);
    let (mvx_int, qfx) = split_quarter_pel(mv_x);
    let (mvy_int_field, qfy) = split_quarter_pel(mv_y_field);
    let rc = vop_rounding_type & 1;
    let origin_field_line = origin_y >> 1;
    if (1..=CASCADE_MAX_SIDE).contains(&block_w) && (1..=CASCADE_MAX_SIDE).contains(&block_h) {
        cascade_block(
            &field,
            origin_x + mvx_int,
            origin_field_line + mvy_int_field,
            block_w,
            block_h,
            qfx,
            qfy,
            rc,
            bits_per_pixel,
            out,
        );
        return;
    }
    let block = MirroredRefBlock::read(
        &field,
        origin_x + mvx_int,
        origin_field_line + mvy_int_field,
        block_w + 1,
        block_h + 1,
    );
    for j in 0..block_h {
        for i in 0..block_w {
            out[j * block_w + i] = interpolate_quarter_pixel_src(
                &block,
                i as i32,
                j as i32,
                qfx,
                qfy,
                rc,
                bits_per_pixel,
            );
        }
    }
}
