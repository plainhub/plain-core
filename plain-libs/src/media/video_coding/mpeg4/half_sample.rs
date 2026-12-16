// Adapted from oxideav-mpeg4video 0.1.12 for decoding (see SOURCE.json).
use crate::media::video_coding::mpeg4::sample::Sample;
#[inline]
pub const fn split_half_pel(mv: i32) -> (i32, bool) {
    let integer = mv >> 1;
    let fraction = (mv & 1) != 0;
    (integer, fraction)
}
#[derive(Debug, Clone, Copy)]
pub struct ReferenceVop<'a, S: Sample = u8> {
    samples: &'a [S],
    width: i32,
    height: i32,
    stride: i32,
}
impl<'a, S: Sample> ReferenceVop<'a, S> {
    pub fn new(samples: &'a [S], width: usize, height: usize) -> Option<Self> {
        Self::with_stride(samples, width, height, width)
    }
    pub fn with_stride(
        samples: &'a [S],
        width: usize,
        height: usize,
        stride: usize,
    ) -> Option<Self> {
        if width == 0 || height == 0 || stride < width {
            return None;
        }
        let last = height.checked_sub(1)?.checked_mul(stride)?;
        let last = last.checked_add(width.checked_sub(1)?)?;
        if last >= samples.len() {
            return None;
        }
        if width > (i32::MAX as usize) / 4
            || height > (i32::MAX as usize) / 4
            || stride > (i32::MAX as usize) / 4
        {
            return None;
        }
        Some(Self {
            samples,
            width: width as i32,
            height: height as i32,
            stride: stride as i32,
        })
    }
    #[inline]
    pub fn fetch_clamped(&self, x: i32, y: i32) -> S {
        let cx = x.clamp(0, self.width - 1);
        let cy = y.clamp(0, self.height - 1);
        let idx = (cy as usize) * (self.stride as usize) + (cx as usize);
        self.samples[idx]
    }
    #[inline]
    pub(crate) fn row_run(&self, x: i32, y: i32, len: usize) -> Option<&'a [S]> {
        if x < 0 || y < 0 || y >= self.height || (x as usize) + len > self.width as usize {
            return None;
        }
        let start = (y as usize) * (self.stride as usize) + (x as usize);
        self.samples.get(start..start + len)
    }
    #[inline]
    pub(crate) fn contains_rect(&self, x: i32, y: i32, w: usize, h: usize) -> bool {
        x >= 0
            && y >= 0
            && (x as usize) + w <= self.width as usize
            && (y as usize) + h <= self.height as usize
    }
}
pub fn fetch_clamped_sample<S: Sample>(
    vop: &ReferenceVop<'_, S>,
    int_x: i32,
    int_y: i32,
    half_x: bool,
    half_y: bool,
    rounding_control: u8,
) -> S {
    let a = vop.fetch_clamped(int_x, int_y);
    let b = if half_x {
        vop.fetch_clamped(int_x + 1, int_y)
    } else {
        a
    };
    let c = if half_y {
        vop.fetch_clamped(int_x, int_y + 1)
    } else {
        a
    };
    let d = if half_x && half_y {
        vop.fetch_clamped(int_x + 1, int_y + 1)
    } else {
        a
    };
    let rc = u32::from(rounding_control & 1);
    match (half_x, half_y) {
        (false, false) => a,
        (true, false) => S::average2(a, b, rc),
        (false, true) => S::average2(a, c, rc),
        (true, true) => S::average4(a, b, c, d, rc),
    }
}

pub fn interpolate_block<S: Sample>(
    vop: &ReferenceVop<'_, S>,
    mv_x: i32,
    mv_y: i32,
    origin_x: i32,
    origin_y: i32,
    block_w: usize,
    block_h: usize,
    vop_rounding_type: u8,
) -> Vec<S> {
    let mut out = vec![S::ZERO; block_w * block_h];
    interpolate_block_into(
        vop,
        mv_x,
        mv_y,
        origin_x,
        origin_y,
        block_w,
        block_h,
        vop_rounding_type,
        &mut out,
    );
    out
}

pub fn interpolate_block_into<S: Sample>(
    vop: &ReferenceVop<'_, S>,
    mv_x: i32,
    mv_y: i32,
    origin_x: i32,
    origin_y: i32,
    block_w: usize,
    block_h: usize,
    vop_rounding_type: u8,
    out: &mut [S],
) {
    assert!(
        out.len() >= block_w * block_h,
        "interpolate_block_into: output buffer too small ({} < {} * {})",
        out.len(),
        block_w,
        block_h,
    );
    let (mvx_int, half_x) = split_half_pel(mv_x);
    let (mvy_int, half_y) = split_half_pel(mv_y);
    let rc = vop_rounding_type & 1;
    let (x0, y0) = (origin_x + mvx_int, origin_y + mvy_int);
    let (need_w, need_h) = (block_w + usize::from(half_x), block_h + usize::from(half_y));
    if block_w > 0 && vop.contains_rect(x0, y0, need_w, need_h) {
        let rc32 = u32::from(rc);
        for (j, dst) in out.chunks_exact_mut(block_w).take(block_h).enumerate() {
            let y = y0 + j as i32;
            let top = vop.row_run(x0, y, need_w).expect("row inside the plane");
            match (half_x, half_y) {
                (false, false) => dst.copy_from_slice(top),
                (true, false) => {
                    for ((d, &a), &b) in dst.iter_mut().zip(top).zip(&top[1..]) {
                        *d = S::average2(a, b, rc32);
                    }
                }
                (false, true) => {
                    let bot = vop
                        .row_run(x0, y + 1, need_w)
                        .expect("row inside the plane");
                    for ((d, &a), &c) in dst.iter_mut().zip(top).zip(bot) {
                        *d = S::average2(a, c, rc32);
                    }
                }
                (true, true) => {
                    let bot = vop
                        .row_run(x0, y + 1, need_w)
                        .expect("row inside the plane");
                    for (i, d) in dst.iter_mut().enumerate() {
                        *d = S::average4(top[i], top[i + 1], bot[i], bot[i + 1], rc32);
                    }
                }
            }
        }
        return;
    }
    for j in 0..block_h {
        for i in 0..block_w {
            let int_x = origin_x + (i as i32) + mvx_int;
            let int_y = origin_y + (j as i32) + mvy_int;
            out[j * block_w + i] = fetch_clamped_sample(vop, int_x, int_y, half_x, half_y, rc);
        }
    }
}
