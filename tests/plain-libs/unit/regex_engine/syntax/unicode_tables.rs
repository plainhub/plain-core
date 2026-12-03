use super::*;
use crate::fnv::FnvHasher;
use std::hash::Hasher;

#[test]
fn static_unicode_ranges_and_fold_targets_match_regex_syntax() {
    let mut hash = FnvHasher::default();
    let mut count = 0;
    let mut ranges = 0;
    let word: &[(&str, &[(char, char)])] = &[("PERL_WORD", perl_word::PERL_WORD)];
    for table in [
        age::BY_NAME,
        general_category::BY_NAME,
        grapheme_cluster_break::BY_NAME,
        property_bool::BY_NAME,
        script::BY_NAME,
        script_extension::BY_NAME,
        sentence_break::BY_NAME,
        word_break::BY_NAME,
        word,
    ] {
        for &(name, set) in table {
            count += 1;
            ranges += set.len();
            hash.write(name.as_bytes());
            hash.write(&(set.len() as u32).to_le_bytes());
            for &(a, b) in set {
                hash.write(&(a as u32).to_le_bytes());
                hash.write(&(b as u32).to_le_bytes());
            }
        }
    }
    assert_eq!((count, ranges), (515, 28204));
    // Fingerprints include the original table order, range boundaries and fold target order.
    assert_eq!(hash.finish(), 0x2955fb5b5337897b);
    assert_eq!(case_folding_simple::CASE_FOLDING_SIMPLE.len(), 2938);
    for &(key, mapping) in case_folding_simple::CASE_FOLDING_SIMPLE {
        hash.write(&(key as u32).to_le_bytes());
        hash.write(&(mapping.len() as u32).to_le_bytes());
        for &c in mapping {
            hash.write(&(c as u32).to_le_bytes());
        }
    }
    assert_eq!(hash.finish(), 0x1e1e761b5ee1029f);
}

#[test]
fn word_boundaries_and_word_class_agree_for_every_scalar() {
    let mut ranges = perl_word::PERL_WORD.iter().peekable();
    for c in (0..=char::MAX as u32).filter_map(char::from_u32) {
        while ranges.peek().is_some_and(|&&(_, end)| end < c) {
            ranges.next();
        }
        let expected = ranges.peek().is_some_and(|&&(start, _)| start <= c);
        assert_eq!(super::super::is_word_character(c), expected, "{c:?}");
    }
}
