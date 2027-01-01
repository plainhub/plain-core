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
