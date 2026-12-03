use super::*;
use crate::regex_engine::syntax::hir::ClassBytesRange as ByteRange;

#[test]
fn unordered_union_compacts_in_the_input_buffer() {
    let mut input: Vec<_> = (0..64)
        .rev()
        .map(|i| ByteRange::new(i * 3, i * 3))
        .collect();
    input.extend([ByteRange::new(4, 6), ByteRange::new(6, 7)]);
    let capacity = input.capacity();
    let set = IntervalSet::new(input);
    assert_eq!(set.intervals()[1], ByteRange::new(3, 7));
    assert_eq!(set.intervals().len(), 63);
    assert_eq!(set.ranges.capacity(), capacity);
}

#[test]
fn complement_reuses_capacity_for_all_endpoint_combinations() {
    for bits in 0u16..256 {
        let mut input = Vec::with_capacity(9);
        for bit in (0..8).rev() {
            if bits & (1 << bit) != 0 {
                input.push(ByteRange::new(bit * 32, bit * 32 + 31));
            }
        }
        let mut set = IntervalSet::new(input);
        let capacity = set.ranges.capacity();
        for negated in [true, false] {
            set.negate();
            for b in 0..=u8::MAX {
                let contains = set
                    .intervals()
                    .iter()
                    .any(|r| r.start() <= b && b <= r.end());
                assert_eq!(contains, (bits & (1 << (b / 32)) != 0) ^ negated);
            }
            assert_eq!(set.ranges.capacity(), capacity);
        }
    }
}

#[test]
fn complement_does_not_append_a_second_copy_of_the_ranges() {
    let mut set = IntervalSet::new((0..64).map(|i| ByteRange::new(i * 4, i * 4)));
    let capacity = set.ranges.capacity();
    set.negate();
    assert_eq!(set.intervals().len(), 64);
    assert_eq!(set.intervals()[63], ByteRange::new(253, 255));
    assert_eq!(set.ranges.capacity(), capacity);
}

#[test]
fn sorted_unicode_classes_merge_without_resorting() {
    for (pattern, yes, no) in [
        (r"^[\p{L}\p{N}_]+$", "界９_", " "),
        (r"^[^\w\s]+$", "!?🦀", "界"),
    ] {
        SORT_CALLS.set(0);
        let re = crate::regex::compile(pattern).unwrap();
        assert!(re.is_match(yes));
        assert!(!re.is_match(no));
        assert_eq!(SORT_CALLS.get(), 0, "{pattern}");
    }
}

#[test]
fn interleaved_range_unions_match_the_byte_membership_oracle() {
    for left in 0u8..64 {
        for right in 0u8..64 {
            let make = |mask: u8, shift: u8| {
                IntervalSet::new((0..6).filter(|i| mask & (1 << i) != 0).map(|i| {
                    let lo = 5 * i + shift;
                    ByteRange::new(lo, lo + 2)
                }))
            };
            for shift in 0..=4 {
                let mut set = make(left, 0);
                set.union(&make(right, shift));
                assert!(set.is_canonical());
                for b in 0..=32 {
                    let expected = (0..6).any(|i| {
                        let lo = 5 * i;
                        (left & (1 << i) != 0 && (lo..=lo + 2).contains(&b))
                            || (right & (1 << i) != 0 && (lo + shift..=lo + shift + 2).contains(&b))
                    });
                    assert_eq!(
                        set.intervals()
                            .iter()
                            .any(|r| r.start() <= b && b <= r.end()),
                        expected
                    );
                }
            }
        }
    }
}
