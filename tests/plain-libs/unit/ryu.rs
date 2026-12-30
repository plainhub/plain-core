use super::*;
#[test]
fn float_bits_round_trip_including_subnormal_and_signed_zero() {
    let mut buffer = Buffer::new();
    let mut bits = 1_u64;
    for _ in 0..10000 {
        bits = bits
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        let value = f64::from_bits(bits);
        if value.is_finite() {
            assert_eq!(buffer.format(value).parse::<f64>().unwrap().to_bits(), bits);
        }
    }
    for value in [0.0, -0.0, f64::MIN_POSITIVE, f64::MAX, f64::from_bits(1)] {
        assert_eq!(
            buffer.format(value).parse::<f64>().unwrap().to_bits(),
            value.to_bits()
        );
    }
}

#[test]
fn decimal_pairs_keep_positive_exponents_unsigned() {
    let mut buffer = Buffer::new();
    for exponent in 100..200 {
        let text = format!("1e{exponent}");
        let value = text.parse::<f64>().unwrap();
        assert_eq!(buffer.format(value), text);
    }
}

#[test]
fn shortest_decimals_at_binary_rounding_boundaries() {
    let mut buffer = Buffer::new();
    for (value, expected) in [
        (f64::from_bits(1), "5e-324"),
        (f64::MIN_POSITIVE.next_down(), "2.225073858507201e-308"),
        (f64::MIN_POSITIVE, "2.2250738585072014e-308"),
        (1.0_f64.next_down(), "0.9999999999999999"),
        (1.0_f64.next_up(), "1.0000000000000002"),
        (1e23, "1e23"),
        (f64::MAX, "1.7976931348623157e308"),
    ] {
        assert_eq!(buffer.format(value), expected);
    }
}

#[test]
fn form_and_json_formatters_share_nonfinite_spellings() {
    for (value, expected) in [
        (f64::NAN, "NaN"),
        (-f64::NAN, "NaN"),
        (f64::INFINITY, "inf"),
        (f64::NEG_INFINITY, "-inf"),
    ] {
        let mut form = Buffer::new();
        let mut json = crate::zmij::Buffer::new();
        assert_eq!(form.format(value), expected);
        assert_eq!(form.format(value as f32), expected);
        assert_eq!(json.format(value), expected);
        assert_eq!(json.format(value as f32), expected);
    }
}
