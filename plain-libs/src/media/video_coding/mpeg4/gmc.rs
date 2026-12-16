// Adapted from oxideav-mpeg4video 0.1.12 for decoding (see SOURCE.json).
use crate::media::video_coding::mpeg4::half_sample::ReferenceVop;
use crate::media::video_coding::mpeg4::sample::Sample;
use crate::media::video_coding::mpeg4::warp::WarpGeometry;
pub const MB_LUMA_SIDE: usize = 16;
pub const MB_CHROMA_SIDE: usize = 8;
#[inline]
fn div_floor(n: i64, d: i64) -> i64 {
    debug_assert!(d > 0);
    let q = n / d;
    let r = n % d;
    if r != 0 && (r < 0) { q - 1 } else { q }
}
#[inline]
fn reconstruct_sample<S: Sample>(
    reference: &ReferenceVop<'_, S>,
    cap_f: i64,
    cap_g: i64,
    s: i64,
    rc: i64,
    bpp: u32,
) -> u16 {
    let fx = div_floor(cap_f, s);
    let fy = div_floor(cap_g, s);
    let ri = cap_f - fx * s;
    let rj = cap_g - fy * s;
    let y00 = i64::from(reference.fetch_clamped(fx as i32, fy as i32).working());
    let y01 = i64::from(
        reference
            .fetch_clamped((fx + 1) as i32, fy as i32)
            .working(),
    );
    let y10 = i64::from(
        reference
            .fetch_clamped(fx as i32, (fy + 1) as i32)
            .working(),
    );
    let y11 = i64::from(
        reference
            .fetch_clamped((fx + 1) as i32, (fy + 1) as i32)
            .working(),
    );
    let numer =
        (s - rj) * ((s - ri) * y00 + ri * y01) + rj * ((s - ri) * y10 + ri * y11) + s * s / 2 - rc;
    let value = numer / (s * s);
    let max = (1i64 << bpp) - 1;
    value.clamp(0, max) as u16
}
pub fn gmc_luma_prediction<S: Sample>(
    geometry: &WarpGeometry,
    reference: &ReferenceVop<'_, S>,
    mb_x: i64,
    mb_y: i64,
    rounding_control: u8,
    bits_per_pixel: u32,
) -> [S; MB_LUMA_SIDE * MB_LUMA_SIDE] {
    let mut out = [S::ZERO; MB_LUMA_SIDE * MB_LUMA_SIDE];
    let s = geometry.s;
    let rc = i64::from(rounding_control);
    for y in 0..MB_LUMA_SIDE {
        for x in 0..MB_LUMA_SIDE {
            let i = mb_x + x as i64;
            let j = mb_y + y as i64;
            let [cap_f, cap_g] = geometry.luma_fg(i, j);
            let sample = reconstruct_sample(reference, cap_f, cap_g, s, rc, bits_per_pixel);
            out[y * MB_LUMA_SIDE + x] = S::narrow(i32::from(sample));
        }
    }
    out
}
pub fn gmc_chroma_prediction<S: Sample>(
    geometry: &WarpGeometry,
    reference: &ReferenceVop<'_, S>,
    cb_x: i64,
    cb_y: i64,
    rounding_control: u8,
    bits_per_pixel: u32,
) -> [S; MB_CHROMA_SIDE * MB_CHROMA_SIDE] {
    let mut out = [S::ZERO; MB_CHROMA_SIDE * MB_CHROMA_SIDE];
    let s = geometry.s;
    let rc = i64::from(rounding_control);
    for y in 0..MB_CHROMA_SIDE {
        for x in 0..MB_CHROMA_SIDE {
            let ic = cb_x + x as i64;
            let jc = cb_y + y as i64;
            let [cap_fc, cap_gc] = geometry.chroma_fg(ic, jc);
            let sample = reconstruct_sample(reference, cap_fc, cap_gc, s, rc, bits_per_pixel);
            out[y * MB_CHROMA_SIDE + x] = S::narrow(i32::from(sample));
        }
    }
    out
}
