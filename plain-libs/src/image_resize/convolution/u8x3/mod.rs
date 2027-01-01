use super::{Coefficients, Convolution};
use crate::image_resize::convolution::optimisations::Normalizer16;
use crate::image_resize::convolution::vertical_u8::vert_convolution_u8;
use crate::image_resize::pixels::U8x3;
use crate::image_resize::{CpuExtensions, ImageView, ImageViewMut};

#[cfg(target_arch = "x86_64")]
mod avx2;
#[cfg(target_arch = "aarch64")]
mod neon;
#[cfg(target_arch = "x86_64")]
mod sse4;
#[cfg(target_arch = "wasm32")]
mod wasm32;

impl_u8_convolution!(U8x3, 3);

// Resize independent strips while retaining the global Lanczos sampling grid.
// Only the source rows touched by each strip (including filter overlap) are reconstructed.
#[cfg(feature = "thumbnails")]
pub(crate) fn map_rgb_bands<T: Send>(
    source: (u32, u32),
    target: (u32, u32),
    read: impl Fn(usize, &mut [u8]) + Sync,
    consume: impl Fn(&[u8], usize) -> T + Sync,
) -> Vec<T> {
    use crate::image_resize::{images::{TypedImage, TypedImageRef}, threading};
    let (sw, sh) = source;
    let (w, h) = target;
    let (filter, support) = super::get_filter_func(super::FilterType::Lanczos3);
    let axis = |from, to| Normalizer16::new(super::precompute_coefficients(
        from, 0., from as f64, to, filter, support, true,
    ));
    let horizontal = axis(sw, w);
    let vertical = axis(sh, h);
    let cpu = CpuExtensions::default();
    // Align each worker's share to MCU rows, then subdivide for locality.
    let units = (h as usize).div_ceil(16);
    let parts = threading::batch_parts().min(units);
    let heights = (0..parts).flat_map(|i| {
        let start = 16 * (units * i / parts);
        let end = (16 * (units * (i + 1) / parts)).min(h as usize);
        (start..end).step_by(64).map(move |y| (end - y).min(64))
    });
    let mut windows = vertical.row_windows(heights).peekable();
    let mut jobs = Vec::with_capacity(parts);
    for i in 0..parts {
        let n = (units * (i + 1) / parts - units * i / parts).div_ceil(4);
        jobs.push((windows.by_ref().take(n).collect::<Vec<_>>(), Vec::with_capacity(n)));
    }
    threading::for_each_part(jobs.iter_mut(), |(bands, results)| {
        let (mut src, mut tmp, mut rgb) = (Vec::new(), Vec::new(), Vec::new());
        for (first, span, vertical) in bands {
            let rows = vertical.chunks_len() as u32;
            src.resize((sw * *span * 3) as usize, 0);
            tmp.resize((sw * rows * 3) as usize, 0);
            rgb.resize((w * rows * 3) as usize, 0);
            read(*first, &mut src);
            let input = TypedImageRef::<U8x3>::from_buffer(sw, *span, &src).unwrap();
            let mut mid = TypedImage::<U8x3>::from_buffer(sw, rows, &mut tmp).unwrap();
            let mut out = TypedImage::<U8x3>::from_buffer(w, rows, &mut rgb).unwrap();
            vert_convolution_u8(&input, &mut mid, 0, vertical, cpu);
            horiz_convolution(&mid, &mut out, 0, &horizontal, cpu);
            results.push(consume(&rgb, rows as usize));
        }
    });
    jobs.into_iter().flat_map(|(_, results)| results).collect()
}
