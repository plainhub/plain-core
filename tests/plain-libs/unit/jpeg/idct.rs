use std::cell::Cell;

thread_local! {
    pub(super) static BLOCKS: Cell<usize> = const { Cell::new(0) };
}

#[test]
fn scaled_jpeg_transforms_every_block_on_the_calling_thread() {
    let image = crate::image::RgbImage::from_fn(640, 480, |x, y| {
        crate::image::Rgb([if (x / 8 + y / 8) % 2 == 0 { 64 } else { 192 }; 3])
    });
    let mut bytes = Vec::new();
    crate::image::codecs::jpeg::JpegEncoder::new_with_quality(&mut bytes, 100)
        .encode(
            image.as_raw(),
            640,
            480,
            crate::image::ExtendedColorType::Rgb8,
        )
        .unwrap();
    let mut decoder = crate::jpeg::Decoder::new(bytes.as_slice());
    assert_eq!(decoder.scale(256, 192).unwrap(), (320, 240));
    BLOCKS.set(0);
    let pixels = decoder.decode().unwrap();
    assert_eq!(pixels.len(), 320 * 240 * 3);
    for (i, pixel) in pixels.chunks_exact(3).enumerate() {
        let light = (i % 320 / 4 + i / 320 / 4) % 2 == 1;
        assert_eq!(pixel, &[if light { 192 } else { 64 }; 3]);
    }
    assert_eq!(BLOCKS.get(), 80 * 60 * 3);
}

#[test]
fn constant_reduced_idct_matches_full_stride_including_padding() {
    for dc in [i16::MIN, -1025, -4, 0, 4, 1023, i16::MAX] {
        for q in [1, 7, 255, u16::MAX] {
            let mut block = [0; 64];
            block[0] = dc;
            let mut expected = [17; 28];
            let mut actual = expected;
            super::dequantize_and_idct_block_4x4::<8>(&block, &[q; 64], 7, &mut expected);
            super::dequantize_and_idct_block_4x4::<4>(&block[..16], &[q; 64], 7, &mut actual);
            assert_eq!(actual, expected);
        }
    }
}

#[test]
fn reduced_transform_matches_scalar_for_normal_and_extreme_products() {
    let mut state = 1u32;
    let mut next = || {
        state = state.wrapping_mul(1664525).wrapping_add(1013904223);
        (state >> 16) as u16
    };
    for i in 0..4096 {
        let q = std::array::from_fn(|_| if i % 2 == 0 { next() } else { 1 + next() % 16 });
        let c: [i16; 16] = std::array::from_fn(|_| {
            if i % 2 == 0 {
                next() as i16
            } else {
                (next() % 50) as i16 - 25
            }
        });
        let mut expected = [17; 28];
        let mut actual = expected;
        super::idct4_scalar::<4>(&c, &q, 7, &mut expected);
        super::dequantize_and_idct_block_4x4::<4>(&c, &q, 7, &mut actual);
        assert_eq!(actual, expected);
    }
}
