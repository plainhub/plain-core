use super::*;
#[test]
fn unicode_and_capture_offsets_keep_utf8_boundaries() {
    let re = compile(r"(?P<word>\p{Greek}+)\s+(\d+)").unwrap();
    let text = "前 αβ 123 后";
    let cap = captures(&re, text).unwrap();
    assert_eq!(&text[cap.get_group_by_name("word").unwrap().range()], "αβ");
    assert_eq!(&text[cap.get_group(2).unwrap().range()], "123");
    assert_eq!(re.find(text).unwrap().start(), 4);
}
#[test]
fn invalid_patterns_and_oversized_automata_remain_errors() {
    for pattern in ["(", r"(?-u:\xFF)", "a{999999999}"] {
        assert!(compile(pattern).is_err(), "{pattern}");
    }
    let re = compile(r"\b\w+\b").unwrap();
    assert!(re.is_match("中文"));
    assert!(!compile(r"^a+$").unwrap().is_match("aaab"));
}

#[test]
fn unicode_properties_preserve_boundaries_exclusions_and_case_folding() {
    for (pattern, accepted, rejected) in [
        (r"^\p{gc=Other}$", "\u{e000}", "\u{d7fb}"),
        (r"^\p{Cn}$", "\u{d7ff}", "\u{e000}"),
        (r"^\p{GCB=LV}$", "가", "각"),
        (r"^\p{GCB=LVT}$", "힣", "가"),
        (r"^\p{scx=Hiragana}$", "ー", "A"),
        (r"^\p{sc=Hiragana}$", "あ", "ー"),
        (r"^\p{SB=Lower}$", "é", "É"),
        (r"^\p{WB=ALetter}$", "Ж", "中"),
        (r"^\p{XID_Start}\p{XID_Continue}+$", "界_9", "_9"),
        (r"^\w+$", "α_\u{301}漢९", "a b"),
        (r"(?i)^ksσß$", "Kſςẞ", "Kſςss"),
        (r"(?i)^𐐀$", "𐐨", "a"),
    ] {
        let re = compile(pattern).unwrap();
        assert!(re.is_match(accepted), "{pattern} {accepted:?}");
        assert!(!re.is_match(rejected), "{pattern} {rejected:?}");
    }
    for pattern in [
        r"\p{scx=UnknownScript}",
        r"\p{XID_Bogus}",
        r"\p{GCB=Invalid}",
    ] {
        assert!(compile(pattern).is_err(), "{pattern}");
    }
}

#[test]
#[ignore = "Offline regex compilation and search throughput"]
fn unicode_regex_throughput() {
    use std::{hint::black_box, time::Instant};
    for (name, pattern, input) in [
        (
            "identifier",
            r"\p{XID_Start}\p{XID_Continue}+",
            "123 _! 界_9 ",
        ),
        ("fold", r"(?i)ksσß", "a α Kſςẞ "),
        ("word", r"\b\w+\b", "文件_abc９ ! "),
        ("script", r"\p{scx=Hiragana}+", "abc あーい "),
        ("ascii", r"[a-z]+[0-9]+", "XYZ: test123 "),
        ("negated", r"[^\w\s]+", "中文 !? a "),
        ("union", r"[\p{L}\p{N}_]+", "界１２ abc "),
        ("alternation", r"ab|cd|ef|gh", "ab gh ef "),
    ] {
        let text = input.repeat(512);
        let start = Instant::now();
        for _ in 0..100 {
            black_box(compile(black_box(pattern)).unwrap());
        }
        println!("{name} compile {}", start.elapsed().as_nanos());
        let re = compile(pattern).unwrap();
        let start = Instant::now();
        for _ in 0..100 {
            black_box(re.find_iter(black_box(&text)).count());
        }
        println!("{name} find {}", start.elapsed().as_nanos());
    }
}

#[test]
fn empty_matches_advance_once_and_keep_unicode_boundaries() {
    for (pattern, expected) in [
        ("", vec![0..0, 3..3, 4..4, 8..8]),
        ("a*", vec![0..0, 3..4, 8..8]),
        ("界|a|🙂", vec![0..3, 3..4, 4..8]),
    ] {
        let re = compile(pattern).unwrap();
        let text = "界a🙂";
        assert_eq!(
            re.find_iter(text).map(|m| m.range()).collect::<Vec<_>>(),
            expected
        );
        assert_eq!(re.find_iter(text).count(), expected.len());
        assert_eq!(
            re.captures_iter(text)
                .map(|c| c.get_match().unwrap().range())
                .collect::<Vec<_>>(),
            expected
        );
        assert_eq!(re.captures_iter(text).count(), expected.len());
    }
}

#[test]
fn literal_alternatives_keep_precedence_at_short_and_long_input_boundaries() {
    let re = compile("alpha|alphabet|alpine|beta|gamma|delta|epsilon|omega").unwrap();
    for pad in [0, 1, 15, 16, 31, 32, 63, 64, 129] {
        let prefix = "x".repeat(pad);
        for (suffix, matched) in [
            ("alphabet", "alpha"),
            ("alpine", "alpine"),
            ("omega", "omega"),
        ] {
            let text = format!("{prefix}{suffix}");
            assert_eq!(re.find(&text).unwrap().range(), pad..pad + matched.len());
        }
        assert!(!re.is_match(&format!("{prefix}omeg")));
    }
}
