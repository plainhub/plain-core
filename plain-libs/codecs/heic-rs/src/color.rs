//! Turning decoded YCbCr samples into the caller's chosen pixel layout.
//!
//! The matrix and the sample range both come from the file's `colr` property.
//! When a file carries no `colr` at all the conversion uses BT.709 limited
//! range, which is what unlabelled HEIC means in practice; that fallback is
//! [`Nclx::default`] and is chosen once, here, rather than being guessed at by
//! a parser.
//!
//! # How it is arranged
//!
//! The matrix is integer, not floating point: the private `fixed` module folds
//! the sample scaling, the matrix and the output maximum into five `i32`
//! coefficients, so a channel costs one multiply-accumulate, one rounded shift
//! and one clamp. The chroma upsampler is fused into the walk: a band holds a
//! three-slot ring of horizontally expanded chroma *rows*, never a chroma
//! plane, and blends them vertically inside the colour loop, so each chroma
//! row is expanded once. The loops themselves live in the private `kernel`
//! module, one compiled per pixel layout, and none of them branches on the
//! layout or indexes a plane per sample. A grid's tiles are read in place
//! through the private `source` module rather than composed first.

mod chroma;
mod fixed;
mod kernel;
mod source;

use crate::error::{Error, Result};
use crate::hevc::{ChromaFormat, Frame};
use crate::image::{Image, PixelLayout, check_pixels};
use crate::props::colr::Nclx;
use fixed::{AlphaScale, Coeffs};
use kernel::Mode;
pub(crate) use source::Source;

/// The sample depths this conversion is defined for.
const DEPTHS: core::ops::RangeInclusive<u8> = 8..=16;

/// Convert a region in consecutive rows with a reusable RGB band.
pub fn rgb8_rows(
    frame: &Frame,
    columns: core::ops::Range<u32>,
    rows: core::ops::Range<u32>,
    max_pixels: u64,
    mut visit: impl FnMut(&[u8]),
) -> Result<()> {
    frame.validate()?;
    depth_ok(frame.bit_depth)?;
    check_pixels(frame.width, frame.height, max_pixels)?;
    if columns.is_empty()
        || columns.end > frame.width
        || rows.start > rows.end
        || rows.end > frame.height
    {
        return Err(Error::Malformed("Invalid color conversion region"));
    }
    let source = Source::Frame(frame);
    let nclx = frame.color.unwrap_or_default();
    let coeffs = Coeffs::new(nclx, frame.bit_depth, false);
    let mode = conversion_mode(frame.chroma, false, nclx);
    let columns = columns.start as usize..columns.end as usize;
    let stride = columns.len() * 3;
    let mut scratch = alloc::vec![0; kernel::scratch_len(&source, mode, columns.len())];
    let mut rgb = alloc::vec![0; stride * ROWS_PER_BAND.min(rows.len())];
    for top in (rows.start..rows.end).step_by(ROWS_PER_BAND) {
        let end = (rows.end - top).min(ROWS_PER_BAND as u32) as usize * stride;
        let band = &mut rgb[..end];
        kernel::planes::<3, false, false>(
            &source,
            &coeffs,
            mode,
            &mut scratch,
            band,
            top as usize,
            columns.clone(),
        );
        for row in band.chunks_exact(stride) {
            visit(row);
        }
    }
    Ok(())
}

/// Convert a frame, and optionally an alpha plane, into an image.
///
/// `alpha` is the luma plane of a decoded auxiliary item, at the same size as
/// `frame`; it is used only when `layout` has an alpha channel.
///
/// # Accuracy
///
/// The arithmetic is fixed point. Every channel is within **1 least
/// significant bit** of the same conversion carried out in `f32` and rounded
/// once at the end — the coefficients carry 16 fractional bits for the 8-bit
/// layouts and 13 for the 16-bit ones, which puts the coefficient error three
/// orders of magnitude below one output step, so the only difference that
/// survives is a rounding tie. `tests/color_fixed.rs` holds a float reference
/// implementation and asserts that bound over a randomised sweep of depths,
/// ranges, matrices and layouts.
pub fn convert(
    frame: &Frame,
    alpha: Option<&Frame>,
    nclx: Nclx,
    layout: PixelLayout,
    max_pixels: u64,
    _threads: Option<usize>,
) -> Result<Image> {
    frame.validate()?;
    convert_source(
        &Source::Frame(frame),
        alpha,
        nclx,
        layout,
        max_pixels,
    )
}

/// [`convert`] for any row source: a validated frame, or a grid's tiles read
/// in place through [`crate::grid::Mosaic`], which checked them when it was
/// built.
pub(crate) fn convert_source(
    src: &Source<'_>,
    alpha: Option<&Frame>,
    nclx: Nclx,
    layout: PixelLayout,
    max_pixels: u64,
) -> Result<Image> {
    depth_ok(src.bit_depth())?;
    let (w, h) = (src.width(), src.height());
    let mut image = Image::zeroed(w, h, layout, max_pixels)?;

    let wide = layout.bytes_per_channel() == 2;
    let coeffs = Coeffs::new(nclx, src.bit_depth(), wide);
    let mode = conversion_mode(src.chroma(), layout.is_gray(), nclx);
    run(src, &coeffs, mode, &mut image);

    if let Some(a) = alpha.filter(|_| layout.has_alpha()) {
        depth_ok(a.bit_depth)?;
        let scale = AlphaScale::new(a.bit_depth, coeffs.max_out);
        kernel::alpha(
            &mut image.data,
            a,
            w as usize,
            h as usize,
            layout.bytes_per_pixel(),
            &scale,
        );
    }
    Ok(image)
}

fn conversion_mode(chroma: ChromaFormat, gray: bool, nclx: Nclx) -> Mode {
    if chroma == ChromaFormat::Monochrome || gray {
        Mode::Luma
    } else if nclx.matrix.is_identity() {
        Mode::Identity
    } else {
        Mode::Matrix
    }
}

/// Reject depths outside the fixed-point coefficient range.
fn depth_ok(depth: u8) -> Result<()> {
    if DEPTHS.contains(&depth) {
        return Ok(());
    }
    Err(Error::Unsupported("sample bit depth is outside 8 to 16"))
}

/// Pick the loop for this layout. One instantiation per layout, chosen here
/// and never re-examined inside a row.
fn run(src: &Source<'_>, c: &Coeffs, mode: Mode, image: &mut Image) {
    let out = &mut image.data;
    match image.layout {
        PixelLayout::Gray8 => convert_planes::<1, false, false>(src, c, mode, out),
        PixelLayout::Rgb8 => convert_planes::<3, false, false>(src, c, mode, out),
        PixelLayout::Bgr8 => convert_planes::<3, true, false>(src, c, mode, out),
        PixelLayout::Rgba8 => convert_planes::<4, false, false>(src, c, mode, out),
        PixelLayout::Bgra8 => convert_planes::<4, true, false>(src, c, mode, out),
        PixelLayout::Rgb16 => convert_planes::<6, false, true>(src, c, mode, out),
        PixelLayout::Rgba16 => convert_planes::<8, false, true>(src, c, mode, out),
    }
}

const ROWS_PER_BAND: usize = 16;

fn convert_planes<const N: usize, const BGR: bool, const WIDE: bool>(
    src: &Source<'_>,
    c: &Coeffs,
    mode: Mode,
    out: &mut [u8],
) {
    let w = src.width() as usize;
    let scratch_len = kernel::scratch_len(src, mode, w);
    let mut scratch = alloc::vec![0u16; scratch_len];
    kernel::planes::<N, BGR, WIDE>(src, c, mode, &mut scratch, out, 0, 0..w);
}

#[cfg(test)]
#[path = "../tests/unit/src/color.rs"]
mod tests;
