use super::*;

#[test]
fn shared_fnv_preserves_collision_defense_and_failed_reservation_keeps_entries() {
    let mut map = HeaderMap::<usize>::with_capacity(1024);
    let mask = map.mask;
    let count = DISPLACEMENT_THRESHOLD + 1;
    let mut adjacent = vec![None; count];
    let mut extra = None;
    let mut found = 0;
    for index in 0..1_000_000 {
        let name = HeaderName::from_bytes(format!("x-collision-{index}").as_bytes()).unwrap();
        let position = desired_pos(mask, hash_elem_using(&Danger::Green, &name));
        if position < count {
            if adjacent[position].is_none() {
                adjacent[position] = Some(name);
                found += 1;
            } else if position == 0 && extra.is_none() {
                extra = Some(name);
            }
        }
        if found == count && extra.is_some() {
            break;
        }
    }
    assert_eq!(found, count);
    let mut names: Vec<_> = adjacent.into_iter().map(Option::unwrap).collect();
    names.push(extra.expect("a second initial-bucket key"));
    for (index, name) in names.iter().enumerate() {
        assert_eq!(map.insert(name.clone(), index), None);
    }
    assert!(
        map.danger.is_yellow(),
        "the insertion must displace the whole adjacent cluster"
    );
    let sentinel = HeaderName::from_static("x-trigger-rehash");
    assert_eq!(map.insert(sentinel.clone(), names.len()), None);
    names.push(sentinel);
    assert!(
        map.danger.is_red(),
        "adversarial displacement must select randomized hashing"
    );
    assert!(map.try_reserve(usize::MAX).is_err());
    assert_eq!(map.len(), names.len());
    for (index, name) in names.iter().enumerate() {
        assert_eq!(map.get(name), Some(&index));
    }
}

#[test]
fn consuming_and_draining_keep_interleaved_duplicates_in_entry_order() {
    let names = ["x-a", "x-b", "x-c"].map(HeaderName::from_static);
    for mut order in 0..3usize.pow(6) {
        let mut map = HeaderMap::<usize>::with_capacity(12);
        let mut groups = [vec![0], vec![1], vec![2]];
        for (i, name) in names.iter().enumerate() {
            map.insert(name.clone(), i);
        }
        for value in 3..9 {
            let index = order % 3;
            order /= 3;
            map.append(names[index].clone(), value);
            groups[index].push(value);
        }
        let mut expected = Vec::new();
        for (name, values) in names.iter().zip(groups) {
            for (i, v) in values.into_iter().enumerate() {
                expected.push(((i == 0).then(|| name.clone()), v));
            }
        }
        assert_eq!(map.clone().into_iter().collect::<Vec<_>>(), expected);
        let capacity = map.extra_values.capacity();
        assert_eq!(map.drain().collect::<Vec<_>>(), expected);
        assert!(map.is_empty());
        assert_eq!(map.extra_values.capacity(), capacity);
        assert!(map.insert(names[1].clone(), 1).is_none());
    }
}

#[test]
fn dropping_partial_duplicate_iterators_releases_each_value_once() {
    use std::sync::Arc;
    let value = Arc::new(42);
    let mut map = HeaderMap::with_capacity(8);
    for name in ["x-a", "x-b", "x-b", "x-a", "x-b", "x-a"] {
        map.append(name, value.clone());
    }
    let mut owned = map.clone().into_iter();
    drop(owned.nth(1));
    drop(owned);
    assert_eq!(Arc::strong_count(&value), 7);
    drop(map.drain().nth(2));
    assert_eq!(Arc::strong_count(&value), 1);
    assert!(map.is_empty());
}
