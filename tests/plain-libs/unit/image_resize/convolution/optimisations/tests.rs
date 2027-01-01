use super::*;
use crate::image_resize::convolution::Bound;
fn get_coefficients(value: f64) -> Coefficients {
    Coefficients {
        values: vec![value],
        window_size: 1,
        bounds: vec![Bound { start: 0, size: 1 }],
    }
}

#[test]
fn test_minimal_precision() {
    // required for some SIMD optimisations
    assert!(Normalizer16::new(get_coefficients(0.0)).precision() >= 4);
    assert!(Normalizer16::new(get_coefficients(2.0)).precision() >= 4);
}

#[test]
fn clipping_preserves_old_lookup_range_and_handles_extreme_accumulators() {
    for precision in [4, 8, 15] {
        let normalizer = Normalizer16 {
            precision,
            chunks: Vec::new(),
        };
        for value in -512_i32..=511 {
            let accumulator = value << precision;
            let expected = if value < 0 {
                0
            } else if value > 255 {
                255
            } else {
                value as u8
            };
            assert_eq!(normalizer.clip(accumulator), expected);
        }
        assert_eq!(normalizer.clip(i32::MIN), 0);
        assert_eq!(normalizer.clip(i32::MAX), 255);
    }
}

#[cfg(feature = "thumbnails")]
#[test]
fn uneven_bands_keep_filter_precision_and_source_offsets() {
    use crate::image_resize::{ImageViewMut, images::Image, pixels::U8x3, PixelType};
    let mut image = Image::new(9, 7, PixelType::U8x3);
    let mut target = image.typed_image_mut::<U8x3>().unwrap();
    let bands = target.split_by_height_mut(0, 7u32.try_into().unwrap(), 3u32.try_into().unwrap()).unwrap();
    let filter = Normalizer16::new(Coefficients {
        values: vec![0.5, 0.25, 0.125, 1.0, 0.25, 0.25, 0.5],
        window_size: 1,
        bounds: (0..7).map(|i| Bound { start: i * 2, size: 1 }).collect(),
    });
    let precision = filter.precision();
    let rows = filter.into_bands(bands.into_iter()).flat_map(|(_, part)| {
        assert_eq!(part.precision(), precision);
        part.chunks.into_iter().map(|row| row.start)
    }).collect::<Vec<_>>();
    assert_eq!(rows, [0, 2, 4, 6, 8, 10, 12]);
}
