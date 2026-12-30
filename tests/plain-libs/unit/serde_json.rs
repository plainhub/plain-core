use super::*;
use serde::Deserialize;
#[derive(Deserialize)]
struct Borrowed<'a> {
    text: &'a str,
    raw: &'a value::RawValue,
}
#[test]
fn slice_strings_and_raw_values_borrow_original_storage() {
    let input = br#"{"text":"hello","raw":{"n":123}}"#;
    let value: Borrowed<'_> = from_slice(input).unwrap();
    assert_eq!(value.text, "hello");
    assert_eq!(value.raw.get(), r#"{"n":123}"#);
    let range = input.as_ptr_range();
    assert!(range.contains(&value.text.as_ptr()));
    assert!(range.contains(&value.raw.get().as_ptr()));
}
#[test]
fn json_validation_and_exact_float_and_integer_bytes_are_preserved() {
    for bad in [
        "[1,]",
        "{\"a\":1} trailing",
        "\"\\uD800\"",
        "1e9999",
        "01",
        "NaN",
    ] {
        assert!(from_str::<Value>(bad).is_err(), "{bad}");
    }
    assert_eq!(
        to_string(&json!({"min":i64::MIN,"max":u64::MAX,"zero":-0.0})).unwrap(),
        r#"{"max":18446744073709551615,"min":-9223372036854775808,"zero":-0.0}"#
    );
    let error = from_str::<Value>("{\n\"a\":\n}").unwrap_err();
    assert_eq!(error.line(), 3);
}

#[test]
fn deeply_nested_input_retains_the_recursion_limit() {
    let input = "[".repeat(129) + "0" + &"]".repeat(129);
    let error = from_str::<Value>(&input).unwrap_err();
    assert!(error.to_string().contains("recursion limit exceeded"));
}

#[test]
fn number_scanning_preserves_all_input_modes_and_integer_boundaries() {
    let input = "[0,-0,1,-1,0.25,-0.25,1e2,-1E-2,18446744073709551615,-9223372036854775808,18446744073709551616]";
    let slice: Value = from_slice(input.as_bytes()).unwrap();
    let text: Value = from_str(input).unwrap();
    let reader: Value = from_reader(std::io::Cursor::new(input)).unwrap();
    assert_eq!(slice, text);
    assert_eq!(slice, reader);
    assert_eq!(slice[1].as_f64().unwrap().to_bits(), (-0.0_f64).to_bits());
    assert_eq!(slice[4].as_f64(), Some(0.25));
    assert_eq!(slice[5].as_f64(), Some(-0.25));
    assert_eq!(slice[6].as_f64(), Some(100.0));
    assert_eq!(slice[7].as_f64(), Some(-0.01));
    assert_eq!(slice[8].as_u64(), Some(u64::MAX));
    assert_eq!(slice[9].as_i64(), Some(i64::MIN));
    assert_eq!(slice[10].as_f64(), Some(18446744073709551616.0));
    let values: Vec<Value> = Deserializer::from_slice(b"0 1 22 333 -4 0.25 1e2")
        .into_iter()
        .collect::<Result<_>>()
        .unwrap();
    assert_eq!(
        values,
        vec![
            json!(0),
            json!(1),
            json!(22),
            json!(333),
            json!(-4),
            json!(0.25),
            json!(100.0)
        ]
    );
}

#[test]
fn number_scanning_preserves_errors_and_numeric_object_keys() {
    for input in [
        "01", "-01", "-", "1.", "1.e1", "1e", "1e+", "1e--2", "1e9999", "[1 2]", "[1,]", "1_0",
        "0x1", "1\n0",
    ] {
        let slice = from_slice::<Value>(input.as_bytes()).unwrap_err();
        let text = from_str::<Value>(input).unwrap_err();
        let reader = from_reader::<_, Value>(std::io::Cursor::new(input)).unwrap_err();
        assert_eq!(slice.to_string(), text.to_string(), "{input}");
        assert_eq!(slice.to_string(), reader.to_string(), "{input}");
        assert!(
            matches!(
                slice.classify(),
                error::Category::Syntax | error::Category::Eof
            ),
            "{input}"
        );
    }
    let map: std::collections::BTreeMap<i64, String> =
        from_str(r#"{"1":"one","-2":"two"}"#).unwrap();
    assert_eq!(map[&1], "one");
    assert_eq!(map[&-2], "two");
    for input in [
        r#"{"01":"bad"}"#,
        r#"{"1.5":"bad"}"#,
        r#"{"9223372036854775808":"bad"}"#,
    ] {
        assert!(from_str::<std::collections::BTreeMap<i64, String>>(input).is_err());
    }
}

#[test]
fn numeric_arrays_preserve_values_types_and_float_bits_at_each_growth_boundary() {
    for len in [0, 1, 4, 5, 16, 17, 256, 1024] {
        let integers: Vec<_> = (0..len).map(|n| (n as i64 - 511) * 1_000_003).collect();
        let input = format!(
            "[{}]",
            integers
                .iter()
                .map(i64::to_string)
                .collect::<Vec<_>>()
                .join(",")
        );
        let parsed: Value = from_slice(input.as_bytes()).unwrap();
        let values = parsed.as_array().unwrap();
        assert_eq!(values.len(), len);
        for (value, &expected) in values.iter().zip(&integers) {
            assert_eq!(value.as_i64(), Some(expected));
        }
        assert_eq!(from_str::<Value>(&input).unwrap(), parsed);
        assert_eq!(
            from_reader::<_, Value>(std::io::Cursor::new(&input)).unwrap(),
            parsed
        );

        let floats: Vec<_> = (0..len).map(|n| (n as f64 - 511.0) * 0.25).collect();
        let input = format!(
            "[{}]",
            floats
                .iter()
                .map(|value| format!("{value:.2}"))
                .collect::<Vec<_>>()
                .join(",")
        );
        let parsed: Value = from_slice(input.as_bytes()).unwrap();
        let values = parsed.as_array().unwrap();
        assert_eq!(values.len(), len);
        for (value, expected) in values.iter().zip(&floats) {
            let Value::Number(number) = value else {
                panic!("numeric array element must remain a number");
            };
            assert!(number.is_f64());
            assert_eq!(number.as_f64().unwrap().to_bits(), expected.to_bits());
        }
        assert_eq!(from_str::<Value>(&input).unwrap(), parsed);
        assert_eq!(
            from_reader::<_, Value>(std::io::Cursor::new(&input)).unwrap(),
            parsed
        );
    }
}

#[test]
fn boolean_map_keys_preserve_valid_values_and_report_the_whole_invalid_key() {
    type BoolMap = std::collections::BTreeMap<bool, u8>;
    let map = from_str::<BoolMap>(r#"{"true":1,"false":2}"#).unwrap();
    assert_eq!(map[&true], 1);
    assert_eq!(map[&false], 2);
    let input = r#"{"unknown":1}"#;
    for err in [
        from_str::<BoolMap>(input).unwrap_err(),
        from_slice::<BoolMap>(input.as_bytes()).unwrap_err(),
        from_reader::<_, BoolMap>(std::io::Cursor::new(input)).unwrap_err(),
    ] {
        assert!(err.to_string().contains("unknown"), "{err}");
    }
}

#[test]
fn raw_json_keeps_one_complete_value_and_round_trips_nested_objects() {
    use serde::de::{DeserializeSeed, value::{BorrowedStrDeserializer, Error, StringDeserializer}};

    for text in ["{} []", " true", "[1,]"] {
        assert!(raw::ReferenceFromString.deserialize(BorrowedStrDeserializer::<Error>::new(text)).is_err());
        assert!(raw::BoxedFromString.deserialize(StringDeserializer::<Error>::new(text.to_owned())).is_err());
    }

    let value = json!({"hello": {"world": [true, {"name": "张三"}]}, "other": [null, {}]});
    let raw = value::to_raw_value(&value).unwrap();
    assert_eq!(to_value(&raw).unwrap(), value);

    let decoded = from_value::<Box<value::RawValue>>(value.clone()).unwrap();
    assert_eq!(from_str::<Value>(decoded.get()).unwrap(), value);
    assert!(value::RawValue::from_string("{} []".into()).is_err());
}

#[test]
fn integer_visitors_preserve_json_limits_for_values_and_numbers() {
    use serde::de::value::{Error, I128Deserializer, U128Deserializer};

    fn check<'de>(
        input: impl serde::Deserializer<'de, Error = Error> + Copy,
        expected: Option<i128>,
    ) {
        let number = Number::deserialize(input);
        let value = Value::deserialize(input);
        if let Some(n) = expected {
            let value = value.unwrap();
            assert_eq!(value, Value::Number(number.unwrap()));
            assert_eq!(i128::deserialize(&value).unwrap(), n);
            assert_eq!(i128::deserialize(value).unwrap(), n);
        } else {
            assert_eq!(number.unwrap_err().to_string(), "JSON number out of range");
            assert_eq!(value.unwrap_err().to_string(), "JSON number out of range");
        }
    }

    for n in [
        i128::MIN,
        i64::MIN as i128 - 1,
        i64::MIN as i128,
        -1,
        0,
        i64::MAX as i128,
        u64::MAX as i128,
        u64::MAX as i128 + 1,
        i128::MAX,
    ] {
        let representable = (i64::MIN as i128..=u64::MAX as i128).contains(&n);
        check(I128Deserializer::new(n), representable.then_some(n));
    }
    for n in [0, u64::MAX as u128, u64::MAX as u128 + 1, u128::MAX] {
        check(
            U128Deserializer::new(n),
            u64::try_from(n).ok().map(i128::from),
        );
    }
}

#[test]
fn string_scanning_keeps_escape_and_control_offsets_inside_arrays() {
    for n in 0..128 {
        let prefix = "a".repeat(n);
        let input = format!(r#"["first","{prefix}\n好"]"#);
        let values = from_str::<[String; 2]>(&input).unwrap();
        assert_eq!(values[1], format!("{prefix}\n好"));

        let invalid = format!("[\"first\",\"{prefix}\x01\"]");
        let error = from_str::<[String; 2]>(&invalid).unwrap_err();
        assert_eq!(error.column(), invalid.find('\x01').unwrap() + 1);
    }
}

#[test]
fn escaped_strings_preserve_fragment_boundaries_and_stop_on_write_failure() {
    #[derive(Default)]
    struct Fragments(Vec<Vec<u8>>);
    impl std::io::Write for Fragments {
        fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
            self.0.push(bytes.to_vec());
            if bytes == b"\\t" {
                return Err(std::io::ErrorKind::BrokenPipe.into());
            }
            Ok(bytes.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }
    let mut output = Fragments::default();
    let error = to_writer(&mut output, "字\n\tend").unwrap_err();
    assert!(error.is_io());
    assert_eq!(
        output.0,
        [b"\"".as_slice(), "字".as_bytes(), b"\\n", b"\\t"]
    );
    for b in 0..=31u8 {
        let input = char::from(b).to_string();
        let encoded = to_string(&input).unwrap();
        assert_eq!(from_str::<String>(&encoded).unwrap(), input);
    }
}

#[test]
fn escaped_codepoints_keep_utf8_widths_and_byte_only_surrogates() {
    let mixed = r#""a\t\n\u00e9\\\"z""#;
    assert_eq!(from_str::<String>(mixed).unwrap(), "a\t\né\\\"z");
    for invalid in [r#""\n\q""#, r#""\t\u12"#, r#""\n\"#] {
        assert!(from_str::<String>(invalid).is_err());
    }
    let value: String =
        from_str(r#""\u007f\u0080\u07ff\u0800\uffff\ud800\udc00\udbff\udfff""#).unwrap();
    assert_eq!(
        value,
        "\u{7f}\u{80}\u{7ff}\u{800}\u{ffff}\u{10000}\u{10ffff}"
    );
    for (input, bytes) in [
        (r#""\ud800""#, [0xed, 0xa0, 0x80]),
        (r#""\udfff""#, [0xed, 0xbf, 0xbf]),
    ] {
        assert!(from_str::<String>(input).is_err());
        struct RawBytes;
        impl serde::de::Visitor<'_> for RawBytes {
            type Value = Vec<u8>;
            fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str("bytes")
            }
            fn visit_bytes<E: serde::de::Error>(
                self,
                bytes: &[u8],
            ) -> std::result::Result<Vec<u8>, E> {
                Ok(bytes.to_vec())
            }
        }
        let raw =
            serde::Deserializer::deserialize_bytes(&mut Deserializer::from_str(input), RawBytes)
                .unwrap();
        assert_eq!(raw, bytes);
    }
}
