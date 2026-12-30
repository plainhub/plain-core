use super::*;

#[test]
fn adaptive_suffix_consumes_exactly_the_coded_block() {
    // Two levels in reverse order: +5 raises the suffix length to two, then -2.
    let data = [0x07, 0x03, 0xfc];
    let mut reader = BitReader::new(&data);
    let mut out = [0; 16];
    assert_eq!(
        decode_residual_block_into::<16, 16>(&mut reader, 0, &mut out),
        Ok(2)
    );
    assert_eq!(out, [-2, 5, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
    assert_eq!(reader.bit_pos(), 21);
    assert_eq!(
        decode_residual_block_into::<16, 16>(&mut reader, 0, &mut [0; 16]),
        Ok(0)
    );
    assert_eq!(reader.bit_pos(), 22);
}

#[test]
fn level_prefix_boundaries_preserve_value_and_bit_position() {
    let cases: &[(&[u8], usize, i32)] = &[
        (&[0x17], 8, 2),
        (&[0x14, 0, 0x18], 21, -8),
        (&[0x14, 0, 0x0a, 0xc0], 26, -11),
        (&[0x14, 0, 4, 1, 0xa0], 35, 20),
        (&[0x14, 0, 2, 0, 0x28], 37, 2066),
        (&[0x14, 0, 0, 0x43, 0xf7, 0xe0], 43, -32768),
    ];
    for &(bytes, bits, level) in cases {
        let mut reader = BitReader::new(bytes);
        let mut out = [0; 16];
        assert_eq!(
            decode_residual_block_into::<16, 16>(&mut reader, 0, &mut out),
            Ok(1)
        );
        assert_eq!(out[0], level);
        assert_eq!(reader.bit_pos(), bits);
    }
}

#[test]
fn incomplete_suffix_and_out_of_range_levels_do_not_advance_reader() {
    let cases: &[&[u8]] = &[
        &[0x07, 0x03],
        &[0x14, 0, 4, 1],
        &[0x14, 0, 0, 0x43, 0xf7, 0xa0],
        &[0x14, 0, 0, 0x20, 0, 8],
    ];
    for bytes in cases {
        let mut reader = BitReader::new(bytes);
        assert_eq!(
            decode_residual_block_into::<16, 16>(&mut reader, 0, &mut [0; 16]),
            Err(OutOfData)
        );
        assert_eq!(reader.bit_pos(), 0);
    }
}
