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
        decoder.decode_amplitude(&mut input, &table).unwrap(),
        Amplitude {
            value: 128,
            step: 3,
            bits: 10
        }
    );
    assert_eq!(
        decoder.decode_amplitude(&mut input, &table).unwrap(),
        Amplitude {
            value: 0,
            step: 64,
            bits: 2
        }
    );
    assert_eq!(
        decoder.decode_amplitude(&mut input, &table).unwrap(),
        Amplitude::default()
    );
    assert_eq!(decoder.decode(&mut input, &table).unwrap(), 0xf0);
    assert_eq!(
        decoder.decode_amplitude(&mut input, &table).unwrap(),
        Amplitude::default()
    );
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

#[test]
fn fast_ac_matches_scalar_for_every_eleven_bit_prefix() {
    let mut counts = [0; 16];
    counts[1] = 3;
    let table = HuffmanTable::new(&counts, &[0xf9, 0, 0x02], HuffmanTableClass::AC).unwrap();
    for prefix in 0u64..2048 {
        let mut fast = HuffmanDecoder::new();
        fast.bits = prefix << 53;
        fast.num_bits = 11;
        let mut scalar = HuffmanDecoder::new();
        scalar.bits = fast.bits;
        scalar.num_bits = 16;
        let entry = fast.decode_amplitude(&mut &[][..], &table).unwrap();
        if prefix >= 1536 {
            assert_eq!(entry, Amplitude::default());
            assert_eq!(fast.num_bits, 11);
            continue;
        }
        let code = scalar.decode(&mut &[][..], &table).unwrap();
        if code == 0 {
            assert_eq!(entry.step, 64);
        } else {
            assert_eq!(entry.step, (code >> 4) + 1);
            assert_eq!(
                entry.value,
                scalar.receive_extend(&mut &[][..], code & 15).unwrap()
            );
        }
        assert_eq!(fast.bits, scalar.bits);
        assert_eq!(fast.num_bits + 5, scalar.num_bits);
    }
}

#[test]
fn entropy_offsets_track_partial_bytes_and_stuffing() {
    // Real entropy data ending with FF 00 (one encoded FF) and a restart marker.
    let raw = [
        0xd2, 0xf0, 0x00, 0xc0, 0x24, 0xe3, 0x1c, 0x64, 0xff, 0x00, 0x9e, 0xd4, 0xe3, 0xb8, 0x9e,
        0xc7, 0xff, 0xd0,
    ];
    let mut input = raw.as_slice();
    let mut decoder = HuffmanDecoder::new();
    for bit in 0..=80 {
        assert_eq!(
            decoder.offset(&raw, input),
            Some(bit + if bit >= 72 { 8 } else { 0 })
        );
        decoder.get_bits(&mut input, 1).unwrap();
    }
    decoder.get_bits(&mut input, 15).unwrap();
    decoder.get_bits(&mut input, 15).unwrap();
    decoder.get_bits(&mut input, 15).unwrap();
    assert_eq!(decoder.offset(&raw, input), None);
}

#[test]
fn tail_lookup_does_not_consume_the_next_block() {
    let mut counts = [0; 16];
    counts[1] = 3;
    let ac = HuffmanTable::new(&counts, &[0x01, 0, 0xf0], HuffmanTableClass::AC).unwrap();
    let tail = Tail::new(&ac);
    // A nonzero coefficient (00 + 1), ZRL (10), EOB (01), then the next DC bit.
    let data = [0b00110011, 0, 0, 0, 0, 0, 0, 0];
    let mut decoder = HuffmanDecoder::new();
    let mut input = data.as_slice();
    assert_eq!(
        decoder.skip_tail(&mut input, &tail, 25).unwrap(),
        25 + 17 + 64
    );
    assert_eq!(decoder.get_bits(&mut input, 1).unwrap(), 1);
    let mut decoder = HuffmanDecoder::new();
    let mut input = data.as_slice();
    // The first coefficient already fills the block. Fall back to single-symbol decoding.
    assert_eq!(decoder.skip_tail(&mut input, &tail, 63).unwrap(), 63);
    assert_eq!(decoder.get_bits(&mut input, 8).unwrap(), 0b00110011);
}

#[test]
fn dc_differences_match_scalar_or_leave_long_codes_untouched() {
    let mut counts = [0; 16];
    counts[2] = 7;
    let table =
        HuffmanTable::new(&counts, &[0, 1, 3, 8, 9, 11, 12], HuffmanTableClass::DC).unwrap();
    for prefix in 0u64..2048 {
        let mut fast = HuffmanDecoder::new();
        fast.bits = prefix << 53;
        fast.num_bits = 11;
        let mut scalar = HuffmanDecoder::new();
        scalar.bits = fast.bits;
        scalar.num_bits = 16;
        let symbol = fast.decode_amplitude(&mut &[][..], &table).unwrap();
        if prefix >= 1024 {
            assert_eq!(symbol.bits, 0);
            assert_eq!(fast.num_bits, 11);
            assert_eq!(fast.bits, scalar.bits);
        } else {
            let size = scalar.decode(&mut &[][..], &table).unwrap();
            let diff = if size == 0 {
                0
            } else {
                scalar.receive_extend(&mut &[][..], size).unwrap()
            };
            assert_eq!(symbol.value, diff);
            assert_eq!(fast.num_bits + 5, scalar.num_bits);
            assert_eq!(fast.bits, scalar.bits);
        }
    }
}

#[test]
fn reduced_ac_pairs_respect_prefix_length_and_eob() {
    let mut counts = [0; 16];
    counts[1] = 3;
    let table = HuffmanTable::new(&counts, &[0x01, 0, 0x34], HuffmanTableClass::AC).unwrap();
    let tail = Tail::new(&table);
    for prefix in 0u64..1 << LUT_BITS {
        let mut reader = HuffmanDecoder::new();
        reader.bits = prefix << (64 - LUT_BITS);
        reader.num_bits = LUT_BITS;
        let mut expected = [Amplitude::default(); 2];
        let mut consumed = 0;
        for item in &mut expected {
            let index = ((prefix << consumed) & ((1 << LUT_BITS) - 1)) as usize;
            let entry = table.amplitudes[index];
            if entry.bits == 0 || consumed + entry.bits > LUT_BITS {
                break;
            }
            consumed += entry.bits;
            *item = entry;
            if entry.step == 64 {
                break;
            }
        }
        if expected[1].bits == 0 {
            expected[1].value = expected[0].value;
        }
        assert_eq!(reader.ac_pair(&mut &[][..], &tail).unwrap(), expected);
        assert_eq!(reader.num_bits, LUT_BITS - consumed);
    }
}
