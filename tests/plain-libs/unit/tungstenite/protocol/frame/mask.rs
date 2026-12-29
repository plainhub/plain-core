#[test]
fn all_mask_alignment_and_tail_lengths() {
    let mask = [0x37, 0xfa, 0x21, 0x3d];
    for offset in 0..8 {
        for len in 0..=257 {
            let mut data: Vec<_> = (0..len + offset + 2).map(|i| i as u8).collect();
            let orig = data.clone();
            let mut expected = orig.clone();
            for i in 0..len {
                expected[offset + i] ^= mask[i % 4];
            }
            super::apply_mask(&mut data[offset..offset + len], mask);
            assert_eq!(data, expected);
            super::apply_mask(&mut data[offset..offset + len], mask);
            assert_eq!(data, orig);
        }
    }
}
