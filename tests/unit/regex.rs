use super::{Regex, compile};
use crate::regex_engine::automata::nfa::thompson::{Compiler, NFA};

fn test_nfa(patterns: &[&str]) -> NFA {
    let hirs = Regex::builder().parse_many(patterns).unwrap();
    Compiler::new().build_many_from_hir(&hirs).unwrap()
}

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
    };

    let nfa = test_nfa(&[r"a[0-9]+", r"b[0-9]+", r"c[0-9]+"]);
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

#[test]
fn unicode_boundary_fallback_preserves_offsets_without_heap_owned_errors() {
    use crate::regex_engine::automata::{
        Input, MatchError,
        dfa::{Automaton, dense},
    };
    let pattern = r"\b\w+\b";
    let text = "文件_abc９ ! ".repeat(512);
    let regex = crate::regex::compile(pattern).unwrap();
    let mut matches = regex.find_iter(&text);
    for (at, _) in text.match_indices("文件_abc９") {
        assert_eq!(matches.next().unwrap().range(), at..at + "文件_abc９".len());
    }
    assert_eq!(matches.next(), None);
    let nfa = test_nfa(&[r"\bfoo"]);
    let dfa = dense::Builder::new()
        .configure(dense::Config::new().unicode_word_boundary(true))
        .build_from_nfa(&nfa)
        .unwrap();
    let err = dfa.try_search_fwd(&Input::new("!界foo")).unwrap_err();
    assert_eq!(err, MatchError::quit("界".as_bytes()[0], 1));
    assert!(!std::mem::needs_drop::<MatchError>());
}
