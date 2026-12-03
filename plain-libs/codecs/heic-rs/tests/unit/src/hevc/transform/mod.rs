thread_local! {
    pub(super) static SCANS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    pub(super) static BLOCKS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

#[test]
fn decode_scans_coefficients_once_per_scaled_block() {
    let input = include_bytes!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../../plain-rs/testdata/still-images/grid.heic"
    ));
    SCANS.set(0);
    BLOCKS.set(0);
    crate::decode(input, &crate::DecodeOptions::default()).unwrap();
    assert!(BLOCKS.get() > 0);
    assert_eq!(SCANS.get(), BLOCKS.get());
}
