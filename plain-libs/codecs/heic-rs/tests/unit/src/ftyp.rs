use crate::{Error, context::Context};

thread_local! {
    pub(super) static BRANDS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

#[test]
fn container_validation_stops_at_first_known_brand() {
    for (major, expected) in [(b"heic", 1), (b"mif1", 1), (b"zzzz", 3)] {
        let mut bytes = b"\0\0\0\x20ftyp".to_vec();
        bytes.extend_from_slice(major);
        bytes.extend_from_slice(b"\0\0\0\0xxxxavisheixavif");
        BRANDS.set(0);
        assert_eq!(
            Context::open(&bytes).unwrap_err(),
            Error::MissingBox("meta")
        );
        assert_eq!(BRANDS.get(), expected);
    }
}

#[test]
fn container_validation_requires_a_minor_version_and_a_recognized_brand() {
    assert_eq!(
        Context::open(b"\0\0\0\x0cftypavif").unwrap_err(),
        Error::Truncated("ftyp minor version")
    );
    assert!(matches!(
        Context::open(b"\0\0\0\x14ftypzzzz\0\0\0\0xxxx").unwrap_err(),
        Error::Unsupported(_)
    ));
}
