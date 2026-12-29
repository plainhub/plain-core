use super::*;

#[test]
fn compiled_patterns_keep_only_the_combined_properties() {
    for patterns in [&["abc"][..], &["(abc)", "^z", "ab", "b$"]] {
        let re = Regex::new_many(patterns).unwrap();
        let info = &re.imp.info;
        assert_eq!(re.pattern_len(), patterns.len());
        assert_eq!(info.memory_usage(), info.props_union().memory_usage());
    }
}

#[test]
fn batch_priority_and_parse_errors_preserve_input_order() {
    let re = Regex::new_many(&["ab", "abc", "界+"]).unwrap();
    let ids: Vec<_> = re
        .find_iter("abc 界界")
        .map(|m| (m.pattern().as_usize(), m.range()))
        .collect();
    assert_eq!(ids, [(0, 0..2), (2, 4..10)]);
    assert!(!Regex::new_many::<&str>(&[]).unwrap().is_match("a"));
    for (patterns, index) in [
        (&[r"(?-u:\xFF)", "("][..], 1),
        (&["ok", r"(?-u:\xFF)"], 1),
        (&["("], 0),
        (&[r"(?-u:\xFF)"], 0),
    ] {
        assert_eq!(
            Regex::new_many(patterns)
                .unwrap_err()
                .pattern()
                .unwrap()
                .as_usize(),
            index
        );
    }
}

#[test]
fn search_and_capture_offsets_survive_engine_fallbacks() {
    for (dfa, hybrid) in [(true, false), (false, true), (false, false)] {
        let config = Regex::config()
            .dfa(dfa)
            .hybrid(hybrid)
            .onepass(false)
            .backtrack(false);
        let re = Regex::builder()
            .configure(config)
            .build(r"ab([0-9]+)z")
            .unwrap();
        let text = "界ab42z!";
        assert!(re.is_match(text));
        assert!(!re.is_match("ab42"));
        assert_eq!(re.find(text).unwrap().range(), 3..8);
        assert_eq!(re.search_half(&Input::new(text)).unwrap().offset(), 8);
        let mut caps = re.create_captures();
        re.captures(text, &mut caps);
        assert_eq!(caps.get_group(1).unwrap().range(), 5..7);
        let mut matched = PatternSet::new(1);
        re.which_overlapping_matches(&Input::new(text), &mut matched);
        assert_eq!(matched.len(), 1);
    }
}
