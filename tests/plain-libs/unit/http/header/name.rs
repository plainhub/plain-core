use super::*;

#[test]
fn short_and_long_names_validate_the_same_alphabet() {
    assert_eq!(
        HeaderName::from_bytes(b"Content-Type").unwrap().as_str(),
        "content-type"
    );
    assert!(HeaderName::from_lowercase(b"Content-Type").is_err());
    for len in [
        1,
        SCRATCH_BUF_SIZE,
        SCRATCH_BUF_SIZE + 1,
        super::super::MAX_HEADER_NAME_LEN,
    ] {
        let mut bytes = vec![b'X'; len];
        assert_eq!(
            HeaderName::from_bytes(&bytes).unwrap().as_str(),
            "x".repeat(len)
        );
        assert!(HeaderName::from_lowercase(&bytes).is_err());
        bytes.fill(b'x');
        assert_eq!(
            HeaderName::from_lowercase(&bytes).unwrap(),
            HeaderName::from_bytes(&bytes).unwrap()
        );
        for bad in [0, b' ', b':', 255] {
            bytes[len - 1] = bad;
            assert!(HeaderName::from_lowercase(&bytes).is_err());
            assert!(HeaderName::from_bytes(&bytes).is_err());
        }
    }
    assert!(HeaderName::from_bytes(&vec![b'a'; super::super::MAX_HEADER_NAME_LEN + 1]).is_err());
}

#[test]
fn every_position_in_blocks_and_tails_is_validated_and_folded() {
    for len in 1..=SCRATCH_BUF_SIZE {
        for i in 0..len {
            let mut input = vec![b'x'; len];
            input[i] = b'Q';
            let name = HeaderName::from_bytes(&input).unwrap();
            assert_eq!(name.as_str().as_bytes()[i], b'q');
            assert!(HeaderName::from_lowercase(&input).is_err());
            input[i] = b'\r';
            assert!(HeaderName::from_bytes(&input).is_err());
        }
    }
}
