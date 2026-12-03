thread_local! {
    pub(super) static SCANS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    pub(super) static BLOCKS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

pub(super) fn check_bounds(levels: &[i32], n: usize, (rows, cols): (usize, usize)) {
    BLOCKS.set(BLOCKS.get() + 1);
    for (y, row) in levels.chunks_exact(n).enumerate() {
        let end = if y < rows { cols } else { 0 };
        assert!(row[end..].iter().all(|&v| v == 0));
    }
}

#[test]
fn decode_uses_significant_positions_without_rescanning_scaled_blocks() {
    let input = include_bytes!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../../plain-rs/testdata/still-images/grid.heic"
    ));
    SCANS.set(0);
    BLOCKS.set(0);
    let ctx = crate::context::Context::open(input).unwrap();
    crate::decode::decode_context(
        &ctx,
        &crate::DecodeOptions::default(),
        &crate::decode::decode_coded,
    )
    .unwrap();
    assert!(BLOCKS.get() > 0);
    assert_eq!(SCANS.get(), 0);
}
