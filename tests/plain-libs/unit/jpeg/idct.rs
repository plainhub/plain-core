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
