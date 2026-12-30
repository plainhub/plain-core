use super::*;
use std::borrow::Cow;
#[test]
fn project_codepages_match_independently_encoded_text() {
    let cases: &[(&Encoding, &[u8], &str)] = &[
        (SHIFT_JIS, &[147, 250, 150, 123, 140, 234], "日本語"),
        (EUC_KR, &[199, 209, 177, 185, 190, 238], "한국어"),
        (BIG5, &[193, 99, 197, 233, 164, 164, 164, 229], "繁體中文"),
        (GBK, &[188, 242, 204, 229, 214, 208, 206, 196], "简体中文"),
        (WINDOWS_874, &[183, 180, 202, 205, 186], "ทดสอบ"),
        (WINDOWS_1250, &[112, 248, 237, 108, 105, 154], "příliš"),
        (WINDOWS_1251, &[239, 240, 232, 236, 229, 240], "пример"),
        (WINDOWS_1253, &[228, 239, 234, 233, 236, 222], "δοκιμή"),
        (WINDOWS_1254, &[246, 114, 110, 101, 107], "örnek"),
        (WINDOWS_1255, &[225, 227, 233, 247, 228], "בדיקה"),
        (WINDOWS_1256, &[199, 206, 202, 200, 199, 209], "اختبار"),
        (WINDOWS_1257, &[226, 98, 111, 108, 115], "ābols"),
        (WINDOWS_1258, &[99, 97, 102, 233], "café"),
        (MACINTOSH, &[99, 97, 102, 142], "café"),
        (
            UTF_8,
            &[
                65, 83, 67, 73, 73, 32, 228, 184, 173, 230, 150, 135, 32, 206, 187,
            ],
            "ASCII 中文 λ",
        ),
        (
            UTF_16LE,
            &[
                65, 0, 83, 0, 67, 0, 73, 0, 73, 0, 32, 0, 45, 78, 135, 101, 32, 0, 187, 3,
            ],
            "ASCII 中文 λ",
        ),
        (
            UTF_16BE,
            &[
                0, 65, 0, 83, 0, 67, 0, 73, 0, 73, 0, 32, 78, 45, 101, 135, 0, 32, 3, 187,
            ],
            "ASCII 中文 λ",
        ),
    ];
    for &(encoding, bytes, expected) in cases {
        assert_eq!(
            encoding
                .decode_without_bom_handling_and_without_replacement(bytes)
                .as_deref(),
            Some(expected)
        );
        let (decoded, _, errors) = encoding.decode(bytes);
        assert!(!errors);
        assert_eq!(decoded, expected);
    }
}
#[test]
fn bom_sniffing_keeps_existing_encoding_override_and_removal() {
    for (bytes, expected) in [
        (b"\xEF\xBB\xBFtext".as_slice(), "text"),
        (b"\xFF\xFEt\0e\0x\0t\0".as_slice(), "text"),
        (b"\xFE\xFF\0t\0e\0x\0t".as_slice(), "text"),
    ] {
        for encoding in [UTF_8, GBK, BIG5, WINDOWS_1251] {
            let (decoded, _, errors) = encoding.decode(bytes);
            assert!(!errors);
            assert_eq!(decoded, expected);
        }
    }
    assert_eq!(
        UTF_8
            .decode_without_bom_handling_and_without_replacement(b"\xEF\xBB\xBFtext")
            .unwrap(),
        "\u{FEFF}text"
    );
}
#[test]
fn malformed_trailing_sequences_preserve_strict_and_lossy_contracts() {
    for (encoding, bytes) in [
        (GBK, b"\xC4".as_slice()),
        (BIG5, b"\xA4".as_slice()),
        (SHIFT_JIS, b"\x82".as_slice()),
        (EUC_KR, b"\xC7".as_slice()),
        (UTF_8, b"\xF0\x9F\x92".as_slice()),
        (UTF_16LE, b"\x41".as_slice()),
        (UTF_16BE, b"\x41".as_slice()),
    ] {
        assert!(
            encoding
                .decode_without_bom_handling_and_without_replacement(bytes)
                .is_none()
        );
        let (decoded, _, errors) = encoding.decode(bytes);
        assert!(errors);
        assert_eq!(decoded, "\u{FFFD}");
    }
}
#[test]
fn ascii_and_valid_utf8_keep_borrowed_storage() {
    let ascii = b"independent ASCII text";
    for encoding in [UTF_8, GBK, BIG5, WINDOWS_1251] {
        let decoded = encoding
            .decode_without_bom_handling_and_without_replacement(ascii)
            .unwrap();
        assert!(matches!(decoded, Cow::Borrowed(_)));
        assert_eq!(decoded.as_ptr(), ascii.as_ptr());
    }
    let input = "中文 λ 한국어".repeat(64);
    let decoded = UTF_8
        .decode_without_bom_handling_and_without_replacement(input.as_bytes())
        .unwrap();
    assert!(matches!(decoded, Cow::Borrowed(_)));
    assert_eq!(decoded.as_ptr(), input.as_ptr());
}
#[test]
fn utf8_simd_and_scalar_error_boundaries_match_the_standard_library() {
    let original = "ASCII 中文 日本語 한국어 café λ ".repeat(6).into_bytes();
    for at in 0..original.len() {
        for value in [0, 0x7F, 0x80, 0xBF, 0xC0, 0xF5, 0xFF] {
            let mut bytes = original.clone();
            bytes[at] = value;
            let strict = UTF_8.decode_without_bom_handling_and_without_replacement(&bytes);
            assert_eq!(
                strict.as_deref(),
                std::str::from_utf8(&bytes).ok(),
                "byte {at}"
            );
            let (lossy, errors) = UTF_8.decode_without_bom_handling(&bytes);
            assert_eq!(lossy, String::from_utf8_lossy(&bytes), "byte {at}");
            assert_eq!(errors, std::str::from_utf8(&bytes).is_err());
        }
    }
}

#[test]
fn legacy_decoder_preserves_ascii_prefix_across_stride_boundaries() {
    for offset in [0, 3, 4, 15, 16, 17, 31, 32, 47] {
        let mut encoded = [b'x'; 48];
        encoded[offset] = 0xe0;
        let expected = format!("{}а{}", "x".repeat(offset), "x".repeat(47 - offset));
        let decoded = WINDOWS_1251
            .decode_without_bom_handling_and_without_replacement(&encoded)
            .unwrap();
        assert_eq!(decoded, expected);
    }
}

#[test]
fn ascii_copy_stops_at_the_first_non_ascii_byte_or_output_limit() {
    for first in 0..=97 {
        let mut bytes = [b'a'; 97];
        if first < bytes.len() {
            bytes[first] = 0xe2;
        }
        for capacity in [0, 1, 15, 16, 17, 31, 32, 63, 64, 96, 97, 98] {
            let mut out = [0xcc; 98];
            let copied = first.min(capacity);
            let stop = (first < bytes.len().min(capacity)).then_some((0xe2, first));
            assert_eq!(ascii::ascii_to_ascii(&bytes, &mut out[..capacity]), stop);
            assert_eq!(&out[..copied], &bytes[..copied]);
            assert!(out[copied..].iter().all(|&byte| byte == 0xcc));
        }
    }
}

#[test]
#[ignore = "Offline encoding throughput"]
fn encoding_throughput() {
    use std::{hint::black_box, time::Instant};
    for (name, input) in [
        ("ascii", "test 0123456789 ".repeat(2048)),
        ("mixed", "Rust 日本語 简体中文 한글 ".repeat(1024)),
        ("small", "abcde λ 가나다".to_string()),
    ] {
        let mut dst = vec![0; input.len()];
        let iterations = if name == "small" { 200000 } else { 2000 };
        let start = Instant::now();
        for _ in 0..iterations {
            black_box(ascii::ascii_to_ascii(
                black_box(input.as_bytes()),
                black_box(&mut dst),
            ));
        }
        println!("{name} copy {}", start.elapsed().as_nanos());
        let start = Instant::now();
        for _ in 0..iterations {
            black_box(utf8_valid_up_to(black_box(input.as_bytes())));
        }
        println!("{name} utf8 {}", start.elapsed().as_nanos());
        let start = Instant::now();
        for _ in 0..iterations {
            black_box(ascii_valid_up_to(black_box(input.as_bytes())));
        }
        println!("{name} validate {}", start.elapsed().as_nanos());
    }
}

#[test]
fn short_utf8_prefix_lengths_match_for_all_multibyte_leads_and_second_bytes() {
    for lead in 0xc0..=0xff {
        for second in 0..=0xff {
            let bytes = [lead, second, 0x80, 0x80];
            for len in [3, 4] {
                let input = &bytes[..len];
                let expected = std::str::from_utf8(input)
                    .err()
                    .map_or(len, |e| e.valid_up_to());
                assert_eq!(utf8_valid_up_to(input), expected, "{input:x?}");
            }
        }
    }
}

#[test]
fn utf16_chunk_splits_keep_partial_units_and_surrogate_pairs() {
    let text = "0123456789abcdef中🙂Ωabc";
    for encoding in [UTF_16LE, UTF_16BE] {
        let mut bytes = vec![0];
        for unit in text.encode_utf16() {
            bytes.extend(if encoding == UTF_16BE {
                unit.to_be_bytes()
            } else {
                unit.to_le_bytes()
            });
        }
        let bytes = &bytes[1..];
        for split in 0..=bytes.len() {
            let mut decoder = encoding.new_decoder_without_bom_handling();
            let mut output = String::with_capacity(text.len() + 4);
            for (part, last) in [(&bytes[..split], false), (&bytes[split..], true)] {
                assert_eq!(
                    decoder.decode_to_string(part, &mut output, last),
                    (CoderResult::InputEmpty, part.len(), false)
                );
            }
            assert_eq!(output, text);
        }
    }
}

#[test]
fn single_byte_table_edges_and_unmapped_bytes_keep_their_meaning() {
    let (text, errors) = WINDOWS_1251.decode_without_bom_handling(b"A\x80\xffZ");
    assert!(!errors);
    assert_eq!(text, "AЂяZ");
    let invalid = b"A\x80\xffZ";
    assert!(
        WINDOWS_1253
            .decode_without_bom_handling_and_without_replacement(invalid)
            .is_none()
    );
    let (text, errors) = WINDOWS_1253.decode_without_bom_handling(invalid);
    assert!(errors);
    assert_eq!(text, "A€\u{fffd}Z");
}

#[test]
fn scalar_utf8_preserves_mixed_width_prefixes_at_every_truncation() {
    let sample = "aλ字🦀b长文本é🦀".repeat(3);
    for end in 0..64 {
        let mut bytes = sample.as_bytes()[..end].to_vec();
        for index in 0..=end {
            if index < end {
                bytes[index] = 0xff;
            }
            let expected = std::str::from_utf8(&bytes).map_or_else(|e| e.valid_up_to(), str::len);
            assert_eq!(utf8_valid_up_to(&bytes), expected);
            if index < end {
                bytes[index] = sample.as_bytes()[index];
            }
        }
    }
}
