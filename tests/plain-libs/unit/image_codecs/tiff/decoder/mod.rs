use super::Decoder;
use crate::image_codecs::tiff::tags::Tag;

#[test]
fn reads_bits_per_sample_from_image_directory() {
    let file = std::fs::File::open(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../plain-rs/testdata/still-images/rgb.tiff"
    ))
    .unwrap();

    let mut decoder = Decoder::new(file).unwrap();
    let mut ifd = decoder.image_ifd();

    let value = ifd
        .find_tag(Tag::BitsPerSample)
        .unwrap()
        .expect("must have BitsPerSample");

    let samples = value.into_u16_vec().unwrap();
    assert_eq!(samples.as_slice(), [8, 8, 8]);
}
