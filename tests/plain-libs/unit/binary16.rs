use super::*;

#[test]
fn round_trips_every_half_encoding_and_quiets_signaling_nans() {
    for bits in 0..=u16::MAX {
        let expected = if bits & 0x7c00 == 0x7c00 && bits & 0x03ff != 0 {
            bits | 0x0200
        } else {
            bits
        };
        assert_eq!(from_f32(to_f32(bits)), expected, "{bits:04x}");
    }
}

#[test]
fn rounds_ties_to_even_at_normal_subnormal_and_overflow_boundaries() {
    assert_eq!(from_f32(1.0 + 2_f32.powi(-11)), 0x3c00);
    assert_eq!(from_f32(1.0 + 3.0 * 2_f32.powi(-11)), 0x3c02);
    assert_eq!(from_f32(2_f32.powi(-25)), 0);
    assert_eq!(from_f32(3.0 * 2_f32.powi(-25)), 2);
    assert_eq!(from_f32(65519.0), 0x7bff);
    assert_eq!(from_f32(65520.0), 0x7c00);
    assert_eq!(from_f32(-0.0), 0x8000);
}

#[test]
fn double_precision_cast_preserves_bits_beyond_a_float32_tie() {
    let tie = 1.0 + 2_f64.powi(-11);
    assert_eq!(from_f64(tie), 0x3c00);
    assert_eq!(from_f64(f64::from_bits(tie.to_bits() + 1)), 0x3c01);
    assert_eq!(from_f64(f64::from_bits(tie.to_bits() - 1)), 0x3c00);
    assert_eq!(from_f64(2_f64.powi(-25)), 0);
    assert_eq!(from_f64(f64::from_bits(2_f64.powi(-25).to_bits() + 1)), 1);
    for bits in 0..=u16::MAX {
        if !to_f32(bits).is_nan() {
            assert_eq!(from_f64(f64::from(to_f32(bits))), bits);
        }
    }
}

#[test]
fn widens_every_half_encoding_to_the_exact_single_precision_bits() {
    for bits in 0..=u16::MAX {
        let exponent = (bits >> 10) & 31;
        let fraction = bits & 1023;
        let magnitude = match (exponent, fraction) {
            (31, 0) => f32::INFINITY.to_bits(),
            (31, _) => 0x7fc0_0000 | (u32::from(fraction) << 13),
            (0, _) => (f32::from(fraction) * 2f32.powi(-24)).to_bits(),
            _ => (f32::from(1024 + fraction) * 2f32.powi(i32::from(exponent) - 25)).to_bits(),
        };
        let sign = u32::from(bits >> 15) << 31;
        assert_eq!(to_f32(bits).to_bits(), sign | magnitude, "{bits:04x}");
    }
}

#[test]
fn rounds_both_sides_of_every_finite_half_midpoint() {
    for lower in 0..0x7bff {
        let midpoint = (to_f32(lower) + to_f32(lower + 1)) * 0.5;
        let even = lower + (lower & 1);
        for (value, expected) in [
            (midpoint.next_down(), lower),
            (midpoint, even),
            (midpoint.next_up(), lower + 1),
        ] {
            assert_eq!(from_f32(value), expected);
            assert_eq!(from_f32(-value), expected | 0x8000);
        }
    }
}
