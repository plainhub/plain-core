#[inline]
pub(crate) fn to_f32(value: u16) -> f32 {
    let sign = u32::from(value & 0x8000) << 16;
    let magnitude = value & 0x7fff;
    let bits = if magnitude < 0x0400 {
        (f32::from(magnitude) * (1.0 / 16_777_216.0)).to_bits()
    } else if magnitude < 0x7c00 {
        (u32::from(magnitude) << 13) + 0x3800_0000
    } else if magnitude == 0x7c00 {
        0x7f80_0000
    } else {
        0x7fc0_0000 | (u32::from(magnitude & 0x03ff) << 13)
    };
    f32::from_bits(sign | bits)
}

#[cfg(feature = "image-search-inference")]
#[inline]
pub(crate) fn from_f32(value: f32) -> u16 {
    let bits = value.to_bits();
    let sign = (bits >> 16) as u16 & 0x8000;
    let magnitude = bits & 0x7fff_ffff;
    let half = if magnitude < 0x3880_0000 {
        // At 0.5 an FP32 step is 2^-24, exactly the spacing of FP16 subnormals.
        (value.abs() + 0.5).to_bits() & 0x007f_ffff
    } else if magnitude < 0x4780_0000 {
        // Keep the low bit when rounding a midpoint to even.
        (magnitude - 0x3800_0000 + 0xfff + ((magnitude >> 13) & 1)) >> 13
    } else if magnitude <= 0x7f80_0000 {
        0x7c00
    } else {
        0x7e00 | ((magnitude >> 13) & 0x03ff)
    };
    sign | half as u16
}

#[cfg(feature = "image-search-inference")]
pub(crate) fn from_f64(value: f64) -> u16 {
    let bits = value.to_bits();
    let sign = ((bits >> 48) as u16) & 0x8000;
    let exponent = ((bits >> 52) & 0x7ff) as i32;
    let fraction = bits & ((1u64 << 52) - 1);
    if exponent == 0x7ff {
        return sign
            | 0x7c00
            | if fraction == 0 {
                0
            } else {
                0x0200 | (fraction >> 42) as u16
            };
    }
    let biased = exponent - 1023 + 15;
    if biased >= 31 {
        return sign | 0x7c00;
    }
    if biased < -10 {
        return sign;
    }
    let (base, mantissa, shift) = if biased <= 0 {
        (0, fraction | (1u64 << 52), 43 - biased as i64)
    } else {
        ((biased as u16) << 10, fraction, 42)
    };
    let kept = (mantissa >> shift) as u16;
    let remainder = mantissa & ((1u64 << shift) - 1);
    let halfway = 1u64 << (shift - 1);
    let round = u16::from(remainder > halfway || remainder == halfway && kept & 1 != 0);
    sign | ((base | kept) + round)
}

#[cfg(all(test, feature = "image-search-inference"))]
#[path = "../../../tests/plain-libs/unit/binary16.rs"]
mod tests;
