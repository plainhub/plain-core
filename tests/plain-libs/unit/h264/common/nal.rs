use super::emulation_unprevent;
use std::borrow::Cow;

#[test]
fn unescape_borrows_unchanged_nals_and_only_removes_valid_escapes() {
    for bytes in [&[][..], &[0, 0, 3], &[0, 0, 3, 4], &[1, 3, 0, 1]] {
        assert!(matches!(emulation_unprevent(bytes), Cow::Borrowed(data) if data == bytes));
    }
    let bytes = [0, 0, 3, 0, 0, 3, 1, 0, 0, 3, 2, 0, 0, 3, 3, 0, 0, 3, 4];
    assert_eq!(
        emulation_unprevent(&bytes).as_ref(),
        &[0, 0, 0, 0, 1, 0, 0, 2, 0, 0, 3, 0, 0, 3, 4]
    );
}
