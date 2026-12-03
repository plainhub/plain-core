use super::*;
use crate::fnv::FnvHasher;
use std::hash::Hasher;

fn scalars() -> impl Iterator<Item = char> {
    (0..=char::MAX as u32).filter_map(char::from_u32)
}

// Fingerprints of the source mappings in scalar order, before sharing the two Unicode versions.
fn check_classes(f: impl Fn(char) -> u8, expected: u64) {
    let mut hash = FnvHasher::default();
    for c in scalars() {
        let value = f(c);
        if value != 0 {
            hash.write(&(c as u32).to_le_bytes());
            hash.write_u8(value);
        }
    }
    assert_eq!(hash.finish(), expected);
}

fn check_decomposition(f: impl Fn(char) -> Option<&'static [char]>, expected: u64) {
    let mut hash = FnvHasher::default();
    for c in scalars() {
        if let Some(sequence) = f(c) {
            hash.write(&(c as u32).to_le_bytes());
            hash.write_u8(sequence.len().try_into().unwrap());
            for &part in sequence {
                hash.write(&(part as u32).to_le_bytes());
            }
        }
    }
    assert_eq!(hash.finish(), expected);
}

#[cfg(feature = "ai-image-search")]
#[test]
fn search_preserves_unicode_9_mappings_and_alignment() {
    check_classes(
        lookups::canonical_combining_class::<false>,
        0xf8a42635fb6f9cb8,
    );
    check_classes(|c| is_combining_mark(c) as u8, 0xe35d85be993dc6f2);
    check_decomposition(
        lookups::canonical_fully_decomposed::<false>,
        0x3f82a0037d5aadd4,
    );
    check_decomposition(lookups::compatibility_fully_decomposed, 0x46e9e31fc1034151);
    assert_eq!(
        nfkc("ﬁＡ𝐿").collect::<Vec<_>>(),
        [('f', 0), ('i', 1), ('A', 0), ('L', 0)]
    );
    assert_eq!(
        nfc("e\u{301}\u{105d2}\u{307}").collect::<Vec<_>>(),
        [('é', -1), ('\u{105d2}', 0), ('\u{307}', 0)]
    );
}

#[cfg(feature = "document-nfc")]
#[test]
fn documents_preserve_unicode_18_mappings_and_composition() {
    check_classes(
        lookups::canonical_combining_class::<true>,
        0xe634f263229c11aa,
    );
    check_decomposition(
        lookups::canonical_fully_decomposed::<true>,
        0x1eb5eaf850023bbb,
    );
    assert_eq!(nfc_text("e\u{301}\u{105d2}\u{307}"), "é\u{105c9}");
    assert_eq!(nfc_text("\u{1100}\u{1161}\u{11a8}"), "각");
}

#[cfg(all(feature = "document-nfc", feature = "ai-image-search"))]
#[test]
#[ignore = "Offline Unicode normalization throughput"]
fn normalization_throughput() {
    use std::hint::black_box;
    use std::time::Instant;
    let mixed = "Photos 照片 Ångström e\u{301} 한글 ＡＢＣ ① 𝐀 𐗒\u{307} ";
    for (name, input) in [
        ("ascii", "Plain Photos 2026 abc. JPG ".repeat(512)),
        ("mixed", mixed.repeat(512)),
        (
            "marks",
            "e\u{301}a\u{308}o\u{302}श्रि กิ \u{1ad2}".repeat(512),
        ),
        ("compatibility", "ﬀＡＢＣ①Ⅻ𝐿𝒀𝓪ﷺ".repeat(512)),
        ("long", mixed.repeat(8192)),
        ("cjk", "照片处理和文档编辑 日本語のテスト".repeat(512)),
        ("hangul", "가나다각힣허한글".repeat(768)),
    ] {
        let mut output = Vec::with_capacity(2 * input.len());
        let measure = |method: &str, run: &mut dyn FnMut()| {
            let repeats = match (name, method) {
                ("ascii", "document") => 20000,
                ("long", _) => 3,
                _ => 40,
            };
            let start = Instant::now();
            for _ in 0..repeats {
                run();
            }
            println!(
                "{name} {method} {:.3} us",
                start.elapsed().as_secs_f64() * 1e6 / repeats as f64
            );
        };
        macro_rules! search {
            ($method:ident) => {
                measure(stringify!($method), &mut || {
                    output.clear();
                    output.extend($method(black_box(&input)));
                    black_box(&output);
                });
            };
        }
        search!(nfd);
        search!(nfkd);
        search!(nfc);
        search!(nfkc);
        measure("document", &mut || {
            black_box(nfc_text(black_box(&input)));
        });
    }
}

#[cfg(feature = "ai-image-search")]
#[test]
fn decomposed_starter_does_not_consume_the_next_scalar() {
    let reads = std::cell::Cell::new(0);
    let input = "éx".chars().inspect(|_| reads.set(reads.get() + 1));
    let mut entries = decompose::new_canonical::<_, (char, isize), false>(input);
    assert!(entries.next().is_some());
    assert_eq!(reads.get(), 1);
    assert_eq!(
        nfd("éx").collect::<Vec<_>>(),
        [('e', 0), ('\u{301}', 1), ('x', 0)]
    );
    assert_eq!(
        nfkd("ﬁx").collect::<Vec<_>>(),
        [('f', 0), ('i', 1), ('x', 0)]
    );
}

#[test]
fn canonical_sequences_recompose_to_the_original_version_specific_set() {
    fn check<const MODERN: bool>(matches: impl Fn(&str, char) -> bool, expected: u64) {
        let mut hash = FnvHasher::default();
        for c in scalars() {
            if let Some(parts) = lookups::canonical_fully_decomposed::<MODERN>(c)
                && matches(&parts.iter().collect::<String>(), c)
            {
                hash.write(&(c as u32).to_le_bytes());
            }
        }
        assert_eq!(hash.finish(), expected);
    }

    // All 940 Unicode 9 and 961 Unicode 18 composition targets in scalar order.
    #[cfg(feature = "ai-image-search")]
    check::<false>(
        |s, c| nfc(s).eq([(c, 1 - s.chars().count() as isize)]),
        0x6162028130061f02,
    );
    #[cfg(feature = "document-nfc")]
    check::<true>(|s, c| nfc_text(s).chars().eq([c]), 0x91f73fa7f609c54f);
}

#[cfg(feature = "ai-image-search")]
#[test]
fn hangul_syllables_emit_one_batch_with_aligned_jamo() {
    for i in 0..11172 {
        let syllable = char::from_u32(0xac00 + i).unwrap();
        let input = syllable.to_string();
        let mut parts = nfd(&input);
        assert_eq!(
            parts.next(),
            Some((char::from_u32(0x1100 + i / 588).unwrap(), 0))
        );
        assert_eq!(
            parts.next(),
            Some((char::from_u32(0x1161 + i / 28 % 21).unwrap(), 1))
        );
        if i % 28 != 0 {
            assert_eq!(
                parts.next(),
                Some((char::from_u32(0x11a7 + i % 28).unwrap(), 1))
            );
        }
        assert_eq!(parts.next(), None);
        assert!(nfkd(&input).eq(nfd(&input)));
        assert!(nfc(&input).eq([(syllable, 0)]));
        assert!(nfkc(&input).eq([(syllable, 0)]));
    }
    assert!(nfd("\u{301}\u{323}각\u{301}").eq([
        ('\u{323}', 0),
        ('\u{301}', 0),
        ('ᄀ', 0),
        ('ᅡ', 1),
        ('ᆨ', 1),
        ('\u{301}', 0),
    ]));
}
