use crate::image_codecs::png::{BitDepth, ColorType, Decoder, Encoder, Filter, Info, Limits};
use std::io::Cursor;

thread_local! {
    pub(super) static PREDICTED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

#[test]
fn paeth_only_predicts_at_changes_in_the_previous_row() {
    for (color, depth, bytes) in [
        (ColorType::Grayscale, BitDepth::Eight, 1),
        (ColorType::Grayscale, BitDepth::Sixteen, 2),
        (ColorType::Rgb, BitDepth::Eight, 3),
        (ColorType::Rgba, BitDepth::Eight, 4),
        (ColorType::Rgb, BitDepth::Sixteen, 6),
        (ColorType::Rgba, BitDepth::Sixteen, 8),
    ] {
        let mut info = Info::with_size(65, 2);
        info.color_type = color;
        info.bit_depth = depth;
        let mut source = vec![127; 65 * bytes];
        source[31 * bytes..48 * bytes].fill(255);
        source.extend((0..65 * bytes).map(|i| (i * 73) as u8));
        let mut encoded = Vec::new();
        let mut encoder = Encoder::with_info(&mut encoded, info).unwrap();
        encoder.set_filter(Filter::Paeth);
        encoder
            .write_header()
            .unwrap()
            .write_image_data(&source)
            .unwrap();

        let mut reader = Decoder::new_with_limits(Cursor::new(encoded), Limits::default())
            .read_info()
            .unwrap();
        let mut pixels = vec![0; source.len()];
        PREDICTED.set(0);
        reader.next_frame(&mut pixels).unwrap();
        assert_eq!(pixels, source);
        assert_eq!(PREDICTED.get(), 3);
    }
}
