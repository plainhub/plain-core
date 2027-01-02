use std::cell::Cell;

thread_local! {
    pub(super) static ROW_BUFFER_SETS: Cell<usize> = const { Cell::new(0) };
}

#[test]
fn decoding_color_jpeg_allocates_one_set_of_row_buffers() {
    let image = crate::image::RgbImage::from_fn(128, 96, |x, y| {
        crate::image::Rgb([x as u8, y as u8, (x + y) as u8])
    });
    let mut bytes = Vec::new();
    crate::image::codecs::jpeg::JpegEncoder::new_with_quality(&mut bytes, 85)
        .encode(
            image.as_raw(),
            128,
            96,
            crate::image::ExtendedColorType::Rgb8,
        )
        .unwrap();
    ROW_BUFFER_SETS.set(0);
    let mut decoder = crate::jpeg::Decoder::new(bytes.as_slice());
    decoder.scale(64, 48).unwrap();
    assert_eq!(decoder.decode().unwrap().len(), 64 * 48 * 3);
    assert_eq!(ROW_BUFFER_SETS.get(), 1);
}

#[test]
fn chroma_matches_integer_interpolation_across_vector_boundaries() {
    use super::{Upsample, UpsamplerH2V2};
    for width in 2..=70 {
        let input: Vec<u8> = (0..width * 2).map(|x| (x * 97 + (x >> 1)) as u8).collect();
        let mut output = vec![0; width * 2 + 1];
        output[width * 2] = 119;
        UpsamplerH2V2.upsample_row(&input, width, 2, width, 1, 2 * width, &mut output);
        let sample = |i: usize| 3 * u16::from(input[i]) + u16::from(input[i + width]);
        for x in 0..2 * width {
            let neighbor = if x % 2 == 0 {
                (x / 2).saturating_sub(1)
            } else {
                (x / 2 + 1).min(width - 1)
            };
            assert_eq!(
                output[x],
                ((3 * sample(x / 2) + sample(neighbor) + 8) >> 4) as u8
            );
        }
        assert_eq!(output[width * 2], 119);
    }
}
