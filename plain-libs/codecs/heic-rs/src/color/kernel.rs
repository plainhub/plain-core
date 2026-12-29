//! The per-row conversion loops.
//!
//! Each loop slices its row out of the plane once and then walks it with
//! iterators, so there is no bounds check per sample and nothing in the body
//! branches on the pixel layout: the layout is a set of const parameters, and
//! one loop is compiled per layout.

use crate::color::chroma::Ring;
use crate::color::fixed::{AlphaScale, Coeffs, output_max};
use crate::color::source::Source;
use crate::hevc::Frame;
use crate::upsample;

/// Which of the three conversions a frame needs.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Mode {
    /// Luma only: a monochrome frame, or a grey output layout.
    Luma,
    /// Matrix 0: the planes already hold G, B and R on the luma scale.
    Identity,
    /// A real matrix, with chroma on its own scale.
    Matrix,
}

/// Samples the chroma ring needs: none when no chroma is read.
fn ring_len(width: usize, mode: Mode) -> usize {
    if mode == Mode::Luma {
        0
    } else {
        Ring::len(width)
    }
}

/// Expanded chroma rows and any scratch needed to assemble the source rows.
pub(crate) fn scratch_len(src: &Source<'_>, mode: Mode, width: usize) -> usize {
    ring_len(width, mode) + src.stitch_len()
}

pub(crate) fn row_converter<const N: usize, const BGR: bool, const WIDE: bool>(
    src: &Source<'_>,
    c: &Coeffs,
    mode: Mode,
    scratch: &mut [u16],
    columns: core::ops::Range<usize>,
) -> impl FnMut(usize, &mut [u8]) -> Option<()> {
    let w = src.width() as usize;
    let chroma = src.chroma();
    let ch = chroma.chroma_size(src.width(), src.height()).1 as usize;
    let x_shift = chroma.x_shift();
    let (ring, stitch) =
        scratch.split_at_mut(core::cmp::min(ring_len(columns.len(), mode), scratch.len()));
    let mut ring = Ring::new(ring, columns.clone());
    let (luma_buf, chroma_buf) = stitch.split_at_mut(core::cmp::min(w, stitch.len()));
    move |y, dst| {
        let luma = src.luma(y, luma_buf)?;
        let luma = &luma[columns.clone()];
        if mode == Mode::Luma {
            row_luma::<N, BGR, WIDE>(dst, luma, c);
            return Some(());
        }
        let (r0, r1, w0) = upsample::row_pair(y, ch, chroma);
        let s0 = ring.slot(src, r0, x_shift, chroma_buf)?;
        let s1 = ring.slot(src, r1, x_shift, chroma_buf)?;
        let (cb0, cr0) = ring.get(s0)?;
        let (cb1, cr1) = ring.get(s1)?;
        let rows = [cb0, cb1, cr0, cr1];
        if mode == Mode::Identity {
            row_identity::<N, BGR, WIDE>(dst, luma, rows, w0, c);
        } else {
            row_matrix::<N, BGR, WIDE>(dst, luma, rows, w0, c);
        }
        Some(())
    }
}

/// Store one opaque pixel before the optional alpha pass.
#[inline(always)]
fn store<const N: usize, const BGR: bool, const WIDE: bool>(
    px: &mut [u8; N],
    r: i32,
    g: i32,
    b: i32,
) {
    let (first, third) = if BGR { (b, r) } else { (r, b) };
    let vals = [first, g, third, output_max(WIDE)];
    if WIDE {
        for (out, v) in px.chunks_exact_mut(2).zip(&vals) {
            out.copy_from_slice(&(*v as u16).to_ne_bytes());
        }
    } else {
        for (out, v) in px.iter_mut().zip(&vals) {
            *out = *v as u8;
        }
    }
}

/// Walk two expanded chroma rows of each plane, blending them vertically
/// into one `(cb, cr)` sample per column.
#[inline(always)]
fn blended<'a>(rows: [&'a [u16]; 4], w0: u32) -> impl Iterator<Item = (u16, u16)> + 'a {
    let [cb0, cb1, cr0, cr1] = rows;
    cb0.iter()
        .zip(cb1)
        .zip(cr0.iter().zip(cr1))
        .map(move |((a0, a1), (b0, b1))| {
            (
                upsample::vblend(*a0, *a1, w0),
                upsample::vblend(*b0, *b1, w0),
            )
        })
}

/// Grey: one luma sample becomes all three channels.
fn row_luma<const N: usize, const BGR: bool, const WIDE: bool>(
    dst: &mut [u8],
    luma: &[u16],
    c: &Coeffs,
) {
    for (px, y) in dst.chunks_exact_mut(N).zip(luma) {
        let Ok(px) = <&mut [u8; N]>::try_from(px) else {
            return;
        };
        let v = Coeffs::finish::<WIDE>((i32::from(*y) - c.y_offset) * c.ky);
        store::<N, BGR, WIDE>(px, v, v, v);
    }
}

/// Matrix 0: luma is green, Cb is blue and Cr is red, all on the luma scale.
fn row_identity<const N: usize, const BGR: bool, const WIDE: bool>(
    dst: &mut [u8],
    luma: &[u16],
    rows: [&[u16]; 4],
    w0: u32,
    c: &Coeffs,
) {
    for (px, (y, (u, v))) in dst
        .chunks_exact_mut(N)
        .zip(luma.iter().zip(blended(rows, w0)))
    {
        let Ok(px) = <&mut [u8; N]>::try_from(px) else {
            return;
        };
        let g = Coeffs::finish::<WIDE>((i32::from(*y) - c.y_offset) * c.ky);
        let b = Coeffs::finish::<WIDE>((i32::from(u) - c.y_offset) * c.ky);
        let r = Coeffs::finish::<WIDE>((i32::from(v) - c.y_offset) * c.ky);
        store::<N, BGR, WIDE>(px, r, g, b);
    }
}

/// The usual case: one multiply-accumulate per channel.
fn row_matrix<const N: usize, const BGR: bool, const WIDE: bool>(
    dst: &mut [u8],
    luma: &[u16],
    rows: [&[u16]; 4],
    w0: u32,
    c: &Coeffs,
) {
    use core::num::Wrapping as W;
    for (px, (y, (cbv, crv))) in dst
        .chunks_exact_mut(N)
        .zip(luma.iter().zip(blended(rows, w0)))
    {
        let Ok(px) = <&mut [u8; N]>::try_from(px) else {
            return;
        };
        let yy = (W(i32::from(*y)) - W(c.y_offset)) * W(c.ky);
        let u = W(i32::from(cbv)) - W(c.c_offset);
        let v = W(i32::from(crv)) - W(c.c_offset);
        let r = Coeffs::finish::<WIDE>((yy + W(c.rv) * v).0);
        let g = Coeffs::finish::<WIDE>((yy + W(c.gu) * u + W(c.gv) * v).0);
        let b = Coeffs::finish::<WIDE>((yy + W(c.bu) * u).0);
        store::<N, BGR, WIDE>(px, r, g, b);
    }
}

/// Fill the alpha channel from a decoded auxiliary plane.
///
/// A second pass over the image, so that the colour loops never branch on
/// whether there is an alpha plane. Samples the plane cannot supply are left
/// as the colour pass wrote them, which is fully opaque.
pub(crate) fn alpha(out: &mut [u8], frame: &Frame, w: usize, h: usize, bpp: usize, s: &AlphaScale) {
    let wide = bpp == 8;
    let off = bpp - if wide { 2 } else { 1 };
    let stride = frame.y_stride as usize;
    for y in 0..h {
        let Some(dst) = out.get_mut(y * w * bpp..(y + 1) * w * bpp) else {
            return;
        };
        let Some(src) = frame.y.get(y * stride..) else {
            return;
        };
        for (px, v) in dst.chunks_exact_mut(bpp).zip(src.iter().take(w)) {
            let a = s.apply(*v);
            if wide {
                let Some(slot) = px.get_mut(off..off + 2) else {
                    return;
                };
                slot.copy_from_slice(&(a as u16).to_ne_bytes());
            } else if let Some(slot) = px.get_mut(off) {
                *slot = a as u8;
            }
        }
    }
}
