use super::super::vop::VopCodingType::*;
use super::*;

#[test]
fn complexity_flags_consume_exact_header_bits_and_validate_markers() {
    // Method 1, all measurement flags set, both marker bits present.
    let data = [0x5f, 0xbe, 0xf7, 0xf6];
    let mut reader = BitReader::new(&data);
    let flags = parse_complexity_estimation(&mut reader).unwrap();
    assert_eq!(reader.bit_position(), 31);
    assert_eq!(
        [I, P, B, S].map(|kind| flags.vop_header_bits(kind, true)),
        [100, 164, 172, 108]
    );
    assert_eq!(flags.vop_header_bits(S, false), 0);
    for marker in [14, 27] {
        let mut bad = data;
        bad[marker / 8] &= !(0x80 >> (marker % 8));
        assert_eq!(
            parse_complexity_estimation(&mut BitReader::new(&bad)).unwrap_err(),
            VolParseError::MarkerBitMissing
        );
    }
    for len in 0..data.len() {
        assert_eq!(
            parse_complexity_estimation(&mut BitReader::new(&data[..len])).unwrap_err(),
            VolParseError::Truncated
        );
    }
}
