use super::*;
#[test]
fn statement_cache_refreshes_recency_before_eviction() {
    let mut cache = LruCache::new(2);
    cache.insert("first", 1);
    cache.insert("second", 2);
    assert_eq!(cache.get("first"), Some(&1));
    cache.insert("third", 3);
    assert_eq!(cache.get("second"), None);
    assert_eq!(cache.get("first"), Some(&1));
    assert_eq!(cache.len(), 2);
}

#[test]
fn large_preview_cache_refreshes_and_reuses_slots() {
    let mut cache = LruCache::new(4096);
    for i in 0..4096 {
        cache.insert(i.to_string(), i);
    }
    assert_eq!(cache.get("0"), Some(&0));
    assert_eq!(cache.insert("1".to_owned(), 999), Some(1));
    cache.insert("4096".to_owned(), 4096);
    assert_eq!(cache.get("2"), None);
    assert_eq!(cache.get("1"), Some(&999));
    assert_eq!(cache.get("0"), Some(&0));
    for i in 4097..16384 {
        cache.insert(i.to_string(), i);
    }
    assert_eq!(cache.len(), 4096);
    assert_eq!(cache.get("12287"), None);
    assert_eq!(cache.remove("12288"), Some(12288));
    assert_eq!(cache.remove("12288"), None);
    assert_eq!(cache.len(), 4095);
    cache.clear();
    assert_eq!(cache.get("16383"), None);
    cache.insert("last".into(), 51);
    assert_eq!(cache.get("last"), Some(&51));
}

#[test]
fn duplicate_evictions_and_zero_capacity_match_queue() {
    use std::collections::VecDeque;
    for capacity in [0, 1, 2, 16, 35] {
        let mut reference = VecDeque::new();
        let mut cache = LruCache::new(capacity);
        let mut seed = 3u64;
        for i in 0..5000 {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1);
            let key = (seed >> 32) % 43;
            let old = reference
                .iter()
                .position(|&(k, _)| k == key)
                .map(|index| reference.remove(index).unwrap().1);
            match seed % 9 {
                0 => assert_eq!(cache.remove(&key), old),
                1..=3 => {
                    assert_eq!(cache.get(&key).copied(), old);
                    if let Some(v) = old {
                        reference.push_back((key, v));
                    }
                }
                _ => {
                    assert_eq!(cache.insert(key, i), old);
                    reference.push_back((key, i));
                    if reference.len() > capacity {
                        reference.pop_front();
                    }
                }
            }
            assert_eq!(cache.len(), reference.len());
            assert!(
                cache
                    .iter()
                    .map(|(k, v)| (*k, *v))
                    .eq(reference.iter().copied())
            );
        }
    }
}

#[test]
fn cache_releases_every_value_once() {
    use std::{cell::Cell, rc::Rc};
    struct Value(Rc<Cell<usize>>);
    impl Drop for Value {
        fn drop(&mut self) {
            self.0.set(self.0.get() + 1);
        }
    }
    let count = Rc::new(Cell::new(0));
    let value = || Value(count.clone());
    let mut cache = LruCache::new(2);
    cache.insert("a", value());
    cache.insert("b", value());
    let replaced = cache.insert("a", value()).unwrap();
    assert_eq!(count.get(), 0);
    cache.insert("c", value());
    assert_eq!(count.get(), 1);
    drop(replaced);
    drop(cache.remove("a"));
    assert_eq!(count.get(), 3);
    cache.clear();
    assert_eq!(count.get(), 4);
    cache.insert("d", value());
    drop(cache);
    assert_eq!(count.get(), 5);
}
