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
fn decimal_pairs_preserve_exponent_signs_and_leading_zeros() {
    let mut buffer = Buffer::new();
    for exponent in 100..200 {
        for e in [exponent, -exponent] {
            let text = format!("1e{e:+}");
            let value = text.parse::<f64>().unwrap();
            assert_eq!(buffer.format(value), text);
        }
    }
}

#[test]
fn finite_f32_values_round_trip_across_the_exponent_table() {
    let mut buffer = Buffer::new();
    for exponent in 0..255 {
        for mantissa in [0, 1, 0x7fffff] {
            let bits = (exponent << 23) | mantissa;
            let text = buffer.format(f32::from_bits(bits));
            assert_eq!(text.parse::<f32>().unwrap().to_bits(), bits);
        }
    }
}
