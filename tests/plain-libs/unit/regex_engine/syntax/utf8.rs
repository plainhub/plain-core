use super::*;

#[test]
fn scalar_range_iteration_needs_no_heap_storage() {
    assert!(!std::mem::needs_drop::<Utf8Sequences>());
}

#[test]
fn byte_ranges_cover_each_unicode_scalar_once_in_order() {
    for (start, end) in [
        ('\0', char::MAX),
        ('\u{41}', '\u{10abcd}'),
        ('\u{801}', '\u{d7fe}'),
        ('\u{d7ff}', '\u{e000}'),
        ('\u{10001}', '\u{10fffe}'),
    ] {
        let mut chars = start..=end;
        for seq in Utf8Sequences::new(start, end) {
            let count = seq
                .as_slice()
                .iter()
                .map(|r| usize::from(r.end - r.start) + 1)
                .product::<usize>();
            for _ in 0..count {
                let mut buf = [0; 4];
                let bytes = chars.next().unwrap().encode_utf8(&mut buf).as_bytes();
                assert_eq!(seq.len(), bytes.len());
                assert!(seq.matches(bytes));
            }
        }
        assert_eq!(chars.next(), None);
    }
    assert!(Utf8Sequences::new('z', 'a').next().is_none());
}
