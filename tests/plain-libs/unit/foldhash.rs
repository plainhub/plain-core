use super::*;
use std::hash::{BuildHasher, Hasher};
#[test]
fn one_state_preserves_its_seed_and_distinguishes_inputs() {
    let state = fast::RandomState::default();
    let mut values = std::collections::HashSet::new();
    for n in 0..1024_u64 {
        let mut a = state.build_hasher();
        a.write_u64(n);
        let mut b = state.build_hasher();
        b.write_u64(n);
        assert_eq!(a.finish(), b.finish());
        assert!(values.insert(a.finish()));
    }
}

#[test]
fn byte_hash_is_independent_of_alignment_at_word_and_chunk_boundaries() {
    let state = fast::RandomState::default();
    let hash = |bytes: &[u8]| {
        let mut h = state.build_hasher();
        h.write(bytes);
        h.finish()
    };
    let data: Vec<u8> = (0..520).map(|i| (i * 37) as u8).collect();
    for len in [
        1, 7, 8, 9, 15, 16, 17, 63, 64, 65, 127, 128, 129, 511, 512, 513,
    ] {
        let expected = hash(&data[..len]);
        for offset in 1..8 {
            let mut bytes = vec![0; offset];
            bytes.extend_from_slice(&data[..len]);
            assert_eq!(hash(&bytes[offset..]), expected);
        }
    }
}

#[test]
fn concurrent_builders_reuse_the_same_seed() {
    let state = fast::RandomState::default();
    std::thread::scope(|scope| {
        let threads =
            std::array::from_fn::<_, 4, _>(|_| scope.spawn(|| state.clone().hash_one([37u8; 257])));
        let results = threads.map(|t| t.join().unwrap());
        assert_eq!(results, [results[0]; 4]);
    });
}
