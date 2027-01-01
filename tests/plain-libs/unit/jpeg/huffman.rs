use super::*;

#[test]
fn fast_ac_consumes_only_the_encoded_bits_including_end_of_block() {
    let mut counts = [0; 16];
    counts[1] = 3;
    let table = HuffmanTable::new(&counts, &[0x28, 0, 0xf0], HuffmanTableClass::AC).unwrap();
    // 00 + eight amplitude bits, 01 EOB, 10 ZRL, 11 undefined.
    let mut input = &[0x20, 0x1b, 0, 0, 0, 0, 0, 0, 0, 0][..];
    let mut decoder = HuffmanDecoder::new();
    assert_eq!(
        decoder.decode_fast_ac(&mut input, &table).unwrap(),
        Some((128, 2))
    );
    assert_eq!(
        decoder.decode_fast_ac(&mut input, &table).unwrap(),
        Some((0, 0))
    );
    assert_eq!(decoder.decode_fast_ac(&mut input, &table).unwrap(), None);
    assert_eq!(decoder.decode(&mut input, &table).unwrap(), 0xf0);
    assert_eq!(decoder.decode_fast_ac(&mut input, &table).unwrap(), None);
}

#[test]
fn six_byte_refill_matches_byte_reader_through_stuffing_and_restart() {
    let data = [
        0xd2, 0xf0, 0x00, 0xc0, 0x24, 0xe3, 0x1c, 0x64, 0xff, 0x00, 0x9e, 0xd4, 0xe3, 0xb8, 0x9e,
        0xc7, 0xff, 0xd0,
    ];
    let mut fast = HuffmanDecoder::new();
    let mut slow = HuffmanDecoder::new();
    let mut input = data.as_slice();
    let mut reference = std::io::BufReader::with_capacity(1, data.as_slice());
    fast.read_bits(&mut input).unwrap();
    assert_eq!(input.len(), data.len() - 6);
    for _ in 0..15 {
        assert_eq!(
            fast.get_bits(&mut input, 8).unwrap(),
            slow.get_bits(&mut reference, 8).unwrap()
        );
    }
    assert_eq!(fast.take_marker(&mut input).unwrap(), Some(Marker::RST(0)));
    assert_eq!(
        slow.take_marker(&mut reference).unwrap(),
        Some(Marker::RST(0))
    );
}
