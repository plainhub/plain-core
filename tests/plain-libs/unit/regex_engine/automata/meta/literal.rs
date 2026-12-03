use super::LITERAL_COUNT;

#[test]
fn only_large_alternations_feed_literals_to_aho_corasick() {
    for (count, expected) in [(2999, 0), (3000, 3000)] {
        let pattern = (0..count)
            .map(|i| format!("item{i:04}x"))
            .collect::<Vec<_>>()
            .join("|");
        LITERAL_COUNT.set(0);
        let re = crate::regex::compile(&pattern).unwrap();
        assert!(re.is_match("item0000x"));
        assert_eq!(re.is_match("item2999x"), count == 3000);
        assert_eq!(LITERAL_COUNT.get(), expected);
    }
}
