// Adapted from amr-nb 0.2.4 for decoding (see SOURCE.json).
pub type Flag = bool;
pub const MAX_32: i32 = i32::MAX;
pub const MIN_32: i32 = i32::MIN;
pub const MAX_16: i16 = i16::MAX;
pub const MIN_16: i16 = i16::MIN;

#[inline]
pub fn add(var1: i16, var2: i16, ov: &mut Flag) -> i16 {
    let sum = var1 as i32 + var2 as i32;
    if sum > 0x7fff {
        *ov = true;
        MAX_16
    } else if sum < -32768 {
        *ov = true;
        MIN_16
    } else {
        sum as i16
    }
}

#[inline]
pub fn sub(var1: i16, var2: i16, ov: &mut Flag) -> i16 {
    let diff = var1 as i32 - var2 as i32;
    if (diff.wrapping_add(32768) as u32) > 0xffff {
        *ov = true;
        if diff > 0x7fff { MAX_16 } else { MIN_16 }
    } else {
        diff as i16
    }
}

#[inline]
pub fn shl(var1: i16, var2: i16, ov: &mut Flag) -> i16 {
    if var2 < 0 {
        shr(var1, -(var2.max(-16)), ov)
    } else if var2 > 15 {
        if var1 == 0 { 0 } else { (var1 >> 15) ^ MAX_16 }
    } else {
        let out = (var1 as i32).wrapping_shl(var2 as u32) as i16;
        if (out as i32).wrapping_shr(var2 as u32) != var1 as i32 {
            (var1 >> 15) ^ MAX_16
        } else {
            out
        }
    }
}

#[inline]
pub fn shr(var1: i16, var2: i16, ov: &mut Flag) -> i16 {
    if var2 == 0 {
        var1
    } else if var2 > 0 {
        var1 >> var2.min(15)
    } else {
        let s = (-(var2 as i32)).min(16) as u32;
        let result = (var1 as i32) << s;
        if result != result as i16 as i32 {
            *ov = true;
            if var1 > 0 { MAX_16 } else { MIN_16 }
        } else {
            result as i16
        }
    }
}

#[inline]
pub fn shr_r(var1: i16, var2: i16, ov: &mut Flag) -> i16 {
    if var2 > 15 {
        return 0;
    }
    let mut out = shr(var1, var2, ov);
    if var2 > 0 && (var1 as i32 & (1i32 << (var2 - 1))) != 0 {
        out = out.wrapping_add(1);
    }
    out
}

#[inline]
pub fn mult(var1: i16, var2: i16, ov: &mut Flag) -> i16 {
    let product = (var1 as i32 * var2 as i32) >> 15;
    if product > 0x7fff {
        *ov = true;
        MAX_16
    } else {
        product as i16
    }
}

#[inline]
pub fn l_mult(var1: i16, var2: i16, ov: &mut Flag) -> i32 {
    let p = var1 as i32 * var2 as i32;
    if p != 0x4000_0000 {
        p << 1
    } else {
        *ov = true;
        MAX_32
    }
}

#[inline]
pub fn l_add(l_var1: i32, l_var2: i32, ov: &mut Flag) -> i32 {
    let (_, o) = l_var1.overflowing_add(l_var2);
    *ov |= o;
    l_var1.saturating_add(l_var2)
}

#[inline]
pub fn l_sub(l_var1: i32, l_var2: i32, ov: &mut Flag) -> i32 {
    let diff = l_var1.wrapping_sub(l_var2);
    if (l_var1 ^ l_var2) < 0 && ((diff ^ l_var1) & MIN_32) != 0 {
        *ov = true;
        if l_var1 < 0 { MIN_32 } else { MAX_32 }
    } else {
        diff
    }
}

#[inline]
pub fn l_mac(l_var3: i32, var1: i16, var2: i16, ov: &mut Flag) -> i32 {
    let p = l_mult(var1, var2, ov);
    l_add(l_var3, p, ov)
}
#[inline]
pub fn l_mac_energy(xs: &[i16], ov: &mut Flag) -> i32 {
    l_mac_energy_from(0, xs, ov)
}
#[inline]
pub fn l_mac_energy_from(init: i32, xs: &[i16], ov: &mut Flag) -> i32 {
    debug_assert!(init >= 0);
    let (sum, any_min) = xs.iter().fold((init as i64, false), |(s, m), &x| {
        (s + 2 * (x as i32 * x as i32) as i64, m | (x == MIN_16))
    });
    if !any_min && sum <= MAX_32 as i64 {
        sum as i32
    } else {
        xs.iter().fold(init, |s, &x| l_mac(s, x, x, ov))
    }
}

#[inline]
pub fn max_abs(v: &[i16]) -> i64 {
    let (lo, hi) = v
        .iter()
        .fold((0i16, 0i16), |(l, h), &c| (l.min(c), h.max(c)));
    (hi as i64).max(-(lo as i64))
}

#[inline]
pub fn sum_abs(v: &[i16]) -> i64 {
    debug_assert!(v.len() <= 1 << 16);
    v.iter().map(|&c| (c as i32).abs()).sum::<i32>() as i64
}
#[inline]
pub fn l_add_energy(xs: &[i16], ov: &mut Flag) -> i32 {
    let (sq, mins) = xs.iter().fold((0i64, 0i64), |(s, m), &x| {
        (s + (x as i32 * x as i32) as i64, m + (x == MIN_16) as i64)
    });
    let sum = 2 * sq - mins;
    *ov |= sum > MAX_32 as i64;
    sum.min(MAX_32 as i64) as i32
}

#[inline]
pub fn l_msu(l_var3: i32, var1: i16, var2: i16, ov: &mut Flag) -> i32 {
    let p = l_mult(var1, var2, ov);
    l_sub(l_var3, p, ov)
}

#[inline]
pub fn l_shl(l_var1: i32, var2: i16, _ov: &mut Flag) -> i32 {
    if var2 > 31 {
        if l_var1 == 0 {
            0
        } else {
            (l_var1 >> 31) ^ MAX_32
        }
    } else if var2 > 0 {
        let out = l_var1.wrapping_shl(var2 as u32);
        if out.wrapping_shr(var2 as u32) != l_var1 {
            (l_var1 >> 31) ^ MAX_32
        } else {
            out
        }
    } else {
        l_var1 >> (-(var2 as i32)).min(31)
    }
}

#[inline]
pub fn l_shr(l_var1: i32, var2: i16, ov: &mut Flag) -> i32 {
    if var2 >= 0 {
        l_var1 >> var2.min(31)
    } else {
        l_shl(l_var1, -(var2.max(-32)), ov)
    }
}

#[inline]
pub fn l_shr_r(l_var1: i32, var2: i16, ov: &mut Flag) -> i32 {
    if var2 > 31 {
        return 0;
    }
    let mut r = l_shr(l_var1, var2, ov);
    if var2 > 0 && (l_var1 & (1i32 << (var2 - 1))) != 0 {
        r = r.wrapping_add(1);
    }
    r
}

#[inline]
pub fn neg_shr(x: i32, n: u32) -> i32 {
    if x < 0 { !((!x) >> n) } else { x >> n }
}

#[inline]
pub fn negate(var1: i16) -> i16 {
    if var1 == MIN_16 { MAX_16 } else { -var1 }
}

#[inline]
pub fn abs_s(var1: i16) -> i16 {
    let y = var1.wrapping_sub((var1 < 0) as i16);
    y ^ (y >> 15)
}

#[inline]
pub fn norm_s(var1: i16) -> i16 {
    if var1 == 0 {
        return 0;
    }
    ((var1 ^ (var1 >> 15)).leading_zeros() as i16) - 1
}

#[inline]
pub fn norm_l(l_var1: i32) -> i16 {
    if l_var1 == 0 {
        return 0;
    }
    ((l_var1 ^ (l_var1 >> 31)).leading_zeros() as i16) - 1
}

#[inline]
pub fn round(l_var1: i32, ov: &mut Flag) -> i16 {
    (l_add(l_var1, 0x8000, ov) >> 16) as i16
}
pub fn div_s(var1: i16, var2: i16) -> i16 {
    if var1 > var2 || var1 < 0 {
        return 0;
    }
    if var1 == 0 {
        return 0;
    }
    if var1 == var2 {
        return MAX_16;
    }
    (((var1 as i32) << 15) / var2 as i32) as i16
}

#[inline]
pub fn l_extract(l_var: i32, _ov: &mut Flag) -> (i16, i16) {
    let temp = l_var >> 16;
    (temp as i16, ((l_var >> 1) - (temp << 15)) as i16)
}

#[inline]
pub fn mpy_32_16(hi: i16, lo: i16, var2: i16, ov: &mut Flag) -> i32 {
    let mut lp = hi as i32 * var2 as i32;
    if lp != 0x4000_0000 {
        lp <<= 1;
    } else {
        *ov = true;
        lp = MAX_32;
    }
    let r = (lo as i32 * var2 as i32) >> 15;
    let s = lp.wrapping_add(r << 1);
    if (lp ^ r) > 0 && (s ^ lp) < 0 {
        *ov = true;
        if lp < 0 { MIN_32 } else { MAX_32 }
    } else {
        s
    }
}
