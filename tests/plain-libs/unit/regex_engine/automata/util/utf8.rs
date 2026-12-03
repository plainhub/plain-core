use super::*;
use crate::regex_engine::automata::util::look::LookMatcher;

#[test]
fn negative_word_boundary_decodes_each_neighbor_once() {
    let matcher = LookMatcher::new();
    for (text, at, expected, reads) in [
        ("界α".as_bytes(), 3, true, 2),
        ("界.".as_bytes(), 3, false, 2),
        ("!?".as_bytes(), 1, true, 2),
        ("字".as_bytes(), 1, false, 1),
        (b"a\xff", 1, false, 2),
        (b"\xffa", 1, false, 1),
        (b"", 0, true, 0),
        (b"x", 0, false, 1),
        (b".", 1, true, 1),
    ] {
        DECODE_CALLS.set(0);
        assert_eq!(matcher.is_word_unicode_negate(text, at).unwrap(), expected);
        assert_eq!(DECODE_CALLS.get(), reads, "{text:?} at {at}");
    }
}

#[test]
fn half_boundaries_decode_only_the_requested_side() {
    let matcher = LookMatcher::new();
    for (text, at, before, after) in [
        ("界.".as_bytes(), 3, false, true),
        (".界".as_bytes(), 1, true, false),
        ("字".as_bytes(), 1, false, false),
        (b"\xff.", 1, false, true),
        (b".\xff", 1, true, false),
    ] {
        DECODE_CALLS.set(0);
        assert_eq!(
            matcher.is_word_start_half_unicode(text, at).unwrap(),
            before
        );
        assert_eq!(DECODE_CALLS.get(), 1);
        DECODE_CALLS.set(0);
        assert_eq!(matcher.is_word_end_half_unicode(text, at).unwrap(), after);
        assert_eq!(DECODE_CALLS.get(), 1);
    }
}
