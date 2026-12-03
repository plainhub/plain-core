use super::*;
use crate::regex;

macro_rules! do_test {
    ($inside: expr, $pattern: expr => @ERROR) => {
        assert!($pattern.find_matches($inside).is_err());
    };
    ($inside: expr, $pattern: expr => $result: expr) => {
        assert_eq!($pattern.find_matches($inside).unwrap(), $result);
        assert_eq!(
            Invert($pattern).find_matches($inside).unwrap(),
            $result
                .into_iter()
                .map(|v: (Offsets, bool)| (v.0, !v.1))
                .collect::<Vec<_>>()
        );
    };
}

#[test]
fn char() {
    do_test!("aba", 'a' => vec![((0, 1), true), ((1, 2), false), ((2, 3), true)]);
    do_test!("bbbba", 'a' => vec![((0, 4), false), ((4, 5), true)]);
    do_test!("aabbb", 'a' => vec![((0, 1), true), ((1, 2), true), ((2, 5), false)]);
    do_test!("", 'a' => vec![((0, 0), false)]);
    do_test!("aaa", 'b' => vec![((0, 3), false)]);
}

#[test]
fn str() {
    do_test!("aba", "a" => vec![((0, 1), true), ((1, 2), false), ((2, 3), true)]);
    do_test!("bbbba", "a" => vec![((0, 4), false), ((4, 5), true)]);
    do_test!("aabbb", "a" => vec![((0, 1), true), ((1, 2), true), ((2, 5), false)]);
    do_test!("aabbb", "ab" => vec![((0, 1), false), ((1, 3), true), ((3, 5), false)]);
    do_test!("aabbab", "ab" =>
        vec![((0, 1), false), ((1, 3), true), ((3, 4), false), ((4, 6), true)]
    );
    do_test!("", "" => vec![((0, 0), false)]);
    do_test!("aaa", "" => vec![((0, 3), false)]);
    do_test!("aaa", "b" => vec![((0, 3), false)]);
}

#[test]
fn functions() {
    let is_b = |c| c == 'b';
    do_test!("aba", is_b => vec![((0, 1), false), ((1, 2), true), ((2, 3), false)]);
    do_test!("aaaab", is_b => vec![((0, 4), false), ((4, 5), true)]);
    do_test!("bbaaa", is_b => vec![((0, 1), true), ((1, 2), true), ((2, 5), false)]);
    do_test!("", is_b => vec![((0, 0), false)]);
    do_test!("aaa", is_b => vec![((0, 3), false)]);
}

#[test]
fn regex() {
    let is_whitespace = regex::compile(r"\s+").unwrap();
    do_test!("a   b", &is_whitespace => vec![((0, 1), false), ((1, 4), true), ((4, 5), false)]);
    do_test!("   a   b   ", &is_whitespace =>
        vec![((0, 3), true), ((3, 4), false), ((4, 7), true), ((7, 8), false), ((8, 11), true)]
    );
    do_test!("", &is_whitespace => vec![((0, 0), false)]);
    do_test!("𝔾𝕠𝕠𝕕 𝕞𝕠𝕣𝕟𝕚𝕟𝕘", &is_whitespace =>
        vec![((0, 16), false), ((16, 17), true), ((17, 45), false)]
    );
    do_test!("aaa", &is_whitespace => vec![((0, 3), false)]);
}

#[test]
fn sys_regex() {
    let is_whitespace = SysRegex::new(r"\s+").unwrap();
    do_test!("a   b", &is_whitespace => vec![((0, 1), false), ((1, 4), true), ((4, 5), false)]);
    do_test!("   a   b   ", &is_whitespace =>
        vec![((0, 3), true), ((3, 4), false), ((4, 7), true), ((7, 8), false), ((8, 11), true)]
    );
    do_test!("", &is_whitespace => vec![((0, 0), false)]);
    do_test!("𝔾𝕠𝕠𝕕 𝕞𝕠𝕣𝕟𝕚𝕟𝕘", &is_whitespace =>
        vec![((0, 16), false), ((16, 17), true), ((17, 45), false)]
    );
    do_test!("aaa", &is_whitespace => vec![((0, 3), false)]);
}

#[test]
fn sparse_matches_reserve_space_for_splits_not_input_bytes() {
    let text = "界".repeat(8192) + ".+";
    let expected = [((0, 24576), false), ((24576, 24578), true)];
    let re = regex::compile(r"\.\+").unwrap();
    let early = ".+".to_owned() + &"界".repeat(8192);
    assert_eq!((&re).find_matches(&early).unwrap().capacity(), 2);
    let literal = ".+".find_matches(&text).unwrap();
    let compiled = (&re).find_matches(&text).unwrap();
    for splits in [literal, compiled] {
        assert_eq!(splits, expected);
        assert!(splits.capacity() <= 8, "capacity {}", splits.capacity());
    }
}

#[test]
fn literal_and_predicate_offsets_survive_unicode_and_adjacent_delimiters() {
    let token = String::from("[字]");
    do_test!("𝕒[字][字]ß", &token => vec![((0,4),false), ((4,9),true), ((9,14),true), ((14,16),false)]);
    do_test!("aaaaa", "aa" => vec![((0,2),true), ((2,4),true), ((4,5),false)]);
    do_test!("字🙂", "" => vec![((0,2),false)]);
    let calls = std::cell::Cell::new(0);
    let splits = (|c: char| {
        calls.set(calls.get() + 1);
        c.is_whitespace()
    })
    .find_matches("界  \t🙂")
    .unwrap();
    assert_eq!(calls.get(), 5);
    assert_eq!(
        splits,
        [
            ((0, 3), false),
            ((3, 4), true),
            ((4, 5), true),
            ((5, 6), true),
            ((6, 10), false)
        ]
    );
}

#[test]
#[ignore = "Offline tokenizer split throughput"]
fn split_throughput() {
    use std::{hint::black_box, time::Instant};
    let sparse = "界".repeat(8192) + ".+";
    let dense = "a b\t".repeat(2048);
    let regex = regex::compile(" ").unwrap();
    fn run(pattern: impl Pattern, text: &str, count: usize) -> std::time::Duration {
        let start = Instant::now();
        for _ in 0..count {
            black_box(pattern.find_matches(black_box(text)).unwrap());
        }
        start.elapsed()
    }
    println!("sparse literal {:?}", run(".+", &sparse, 1000));
    println!(
        "dense predicate {:?}",
        run(char::is_whitespace, &dense, 100)
    );
    println!("dense character {:?}", run(' ', &dense, 100));
    println!("dense literal {:?}", run(" ", &dense, 100));
    println!("dense regex {:?}", run(&regex, &dense, 100));
}

#[test]
fn dense_regex_splits_use_less_than_one_slot_per_input_byte() {
    let re = regex::compile(" ").unwrap();
    let text = "a b\t".repeat(2048);
    let splits = (&re).find_matches(&text).unwrap();
    assert_eq!(splits.len(), 4097);
    assert!(splits.capacity() < text.len());
    assert_eq!(splits[0], ((0, 1), false));
    assert_eq!(splits[4096], ((8190, 8192), false));
}
