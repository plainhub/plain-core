use super::*;
use crate::media::thumbnails::{self as thumb, scale::box_downscale};

thread_local! {
    pub(super) static SCRATCH_BYTES: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

#[test]
fn bitmap_downscale_uses_compact_sums_without_overflowing_large_boxes() {
    for (factor, bytes) in [(8, 2), (64, 2), (258, 4)] {
        let source = Bitmap::new_rgba(vec![255; 12 * factor as usize], 3, factor);
        SCRATCH_BYTES.set(0);
        let result = box_downscale(&source, factor);
        assert_eq!(result.raw().0, [255; 4]);
        assert_eq!(SCRATCH_BYTES.get(), 12 * bytes);
    }
}

#[test]
fn row_filter_matches_rgb_and_rgba_rounding_with_bounded_scratch() {
    fn check<const C: usize>() {
        for (w, h, tw, th) in [
            (129, 67, 16, 16),
            (17, 13, 8, 8),
            (130, 131, 1, 1),
            (7, 5, 32, 32),
        ] {
            let data: Vec<u8> = (0..w * h * C as u32)
                .map(|n| ((n * 17 + 31) % 256) as u8)
                .collect();
            let mut rows = Rows::<C>::new(w, h, tw, th);
            assert_eq!(
                rows.vertical.len(),
                if rows.factor == 1 { 0 } else { w as usize * C }
            );
            assert_eq!(
                std::mem::size_of_val(rows.vertical.as_slice()),
                rows.vertical.len() * 2
            );
            let factor = rows.factor;
            for row in data.chunks_exact(w as usize * C) {
                rows.push(row);
                assert!(rows.buffered < factor);
            }
            let source = if C == 3 {
                Bitmap::new_rgb(data, w, h)
            } else {
                Bitmap::new_rgba(data, w, h)
            };
            let expected = if factor == 1 {
                source
            } else {
                box_downscale(&source, factor)
            };
            assert_eq!(rows.finish().raw(), expected.raw());
        }
    }
    check::<3>();
    check::<4>();
}

#[test]
fn first_row_of_each_group_overwrites_the_previous_filtered_sums() {
    let mut rows = Rows::<3>::new(2, 5, 1, 2);
    let scratch = rows.vertical.as_ptr();
    rows.push(&[200; 6]);
    rows.push(&[100; 6]);
    // The fused 2x2 path reads the sums without writing rounded values back.
    assert_eq!(rows.vertical, [300; 6]);
    assert_eq!(rows.output, [150; 3]);
    rows.push(&[7, 11, 13, 17, 19, 23]);
    assert_eq!(rows.vertical, [7, 11, 13, 17, 19, 23]);
    rows.push(&[9; 6]);
    rows.push(&[42; 6]);
    assert_eq!(rows.vertical.as_ptr(), scratch);
    let bitmap = rows.finish();
    let (pixels, width, height) = bitmap.raw();
    assert_eq!((width, height), (1, 3));
    assert_eq!(pixels, &[150, 150, 150, 11, 12, 14, 42, 42, 42]);
}

#[test]
fn maximum_box_preserves_white_and_partial_edges() {
    let mut rows = Rows::<4>::new(129, 129, 2, 2);
    for _ in 0..129 {
        rows.push(&[255; 129 * 4]);
    }
    let bitmap = rows.finish();
    let (pixels, width, height) = bitmap.raw();
    assert_eq!((width, height), (3, 3));
    assert_eq!(pixels, [255; 3 * 3 * 4]);
}

#[test]
fn png_thumbnail_skips_full_bitmap_filter_and_matches_partial_boxes() {
    use crate::image::{ExtendedColorType, ImageEncoder, codecs::png::PngEncoder};

    let dir = crate::temporary::tempdir().unwrap();
    let path = dir.path().join("partial.png");
    let spec = thumb::ThumbSpec::sanitize(path.to_str().unwrap(), 128, 128, 85, 0);
    for color in [ExtendedColorType::Rgb8, ExtendedColorType::Rgba8] {
        let (w, h) = (1031, 583);
        let pixels: Vec<_> = (0..color.buffer_size(w, h))
            .map(|i| (i * 37) as u8)
            .collect();
        let mut png = Vec::new();
        PngEncoder::new(&mut png)
            .write_image(&pixels, w, h, color)
            .unwrap();
        std::fs::write(&path, &png).unwrap();
        let source = thumb::sniff::sniff_header(&png).unwrap();
        let (tw, th) = thumb::compute_target_size(w, h, 128, 128);
        let full = thumb::decode::image_full(&path).unwrap();
        let expected = thumb::scale::resize_to(full, tw, th);
        assert!(SCRATCH_BYTES.take() > 0);
        let actual = thumb::decode::png_thumbnail(&spec, source).unwrap();
        assert_eq!(SCRATCH_BYTES.get(), 0);
        assert_eq!(actual.raw(), expected.raw());
    }
}

#[test]
fn independent_bands_preserve_partial_box_edges() {
    for factor in [2, 3, 4, 7, 64] {
        let (w, h) = (73, 259);
        let input = (0..w * h * 4).map(|i| (i * 97) as u8).collect::<Vec<_>>();
        let expected = Rows::<4>::filter(&input, w, h, factor);
        let stride = w as usize * 4;
        let actual = Rows::<4>::bands(w, h, factor, |range, rows| {
            for y in range {
                let offset = y as usize * stride;
                rows.push(&input[offset..offset + stride]);
            }
            Ok::<_, ()>(())
        }).unwrap();
        assert_eq!(actual, expected);
    }
}
