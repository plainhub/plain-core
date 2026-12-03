use super::compile;

#[test]
fn packed_literal_search_and_capture_offsets_match_byte_positions() {
    let regex =
        compile("(?P<item>alpha|alphabet|bravo|charlie|delta|echo|foxtrot|golf|hotel)").unwrap();
    for offset in 0..128 {
        for word in [
            "alpha", "alphabet", "bravo", "charlie", "delta", "echo", "foxtrot", "golf", "hotel",
        ] {
            let prefix = "中".repeat(offset);
            let text = format!("{prefix}{word}末尾");
            let found = regex.find(&text).unwrap();
            let expected = if word == "alphabet" { "alpha" } else { word };
            assert_eq!(found.range(), prefix.len()..prefix.len() + expected.len());
            let captures = super::captures(&regex, &text).unwrap();
            assert_eq!(
                captures.get_group_by_name("item").unwrap().range(),
                found.range()
            );
        }
        assert!(!regex.is_match(&"中".repeat(offset)));
    }
}

#[test]
fn dense_search_preserves_pattern_ids_and_offsets_after_long_prefixes() {
    use crate::regex_engine::automata::{
        Input,
        dfa::{Automaton, dense},
        nfa::thompson::NFA,
    };

    let nfa = NFA::new_many(&[r"a[0-9]+", r"b[0-9]+", r"c[0-9]+"]).unwrap();
    let dfa = dense::Builder::new().build_from_nfa(&nfa).unwrap();
    for prefix in ["", "中", &"x".repeat(4096)] {
        for (id, word) in ["a7", "b03", "c123"].into_iter().enumerate() {
            let text = format!("{prefix}{word}!");
            let found = dfa.try_search_fwd(&Input::new(&text)).unwrap().unwrap();
            assert_eq!(found.pattern().as_usize(), id);
            assert_eq!(found.offset(), prefix.len() + word.len());
        }
        assert_eq!(dfa.try_search_fwd(&Input::new(prefix)).unwrap(), None);
    }
}
