use crate::jpeg::parser::Dimensions;
use core::num::Wrapping;
pub(crate) fn choose_idct_size(full_size: Dimensions, requested_size: Dimensions) -> usize {
    fn scaled(len: u16, scale: usize) -> u16 {
        ((len as u32 * scale as u32 - 1) / 8 + 1) as u16
    }
    for &scale in &[1, 2, 4] {
        if scaled(full_size.width, scale) >= requested_size.width
            || scaled(full_size.height, scale) >= requested_size.height
        {
            return scale;
        }
    }
    8
}
pub(crate) fn dequantize_and_idct_block(
    scale: usize,
    coefficients: &[i16; 64],
    quantization_table: &[u16; 64],
    output_linestride: usize,
    output: &mut [u8],
) {
    #[cfg(test)]
    tests::BLOCKS.set(tests::BLOCKS.get() + 1);
    match scale {
        8 => dequantize_and_idct_block_8x8(
            coefficients,
            quantization_table,
            output_linestride,
            output,
        ),
        4 => dequantize_and_idct_block_4x4::<8>(
            coefficients,
            quantization_table,
            output_linestride,
            output,
        ),
        2 => dequantize_and_idct_block_2x2::<8>(
            coefficients,
            quantization_table,
            output_linestride,
            output,
        ),
        1 => dequantize_and_idct_block_1x1(
            coefficients,
            quantization_table,
            output_linestride,
            output,
        ),
        _ => panic!("Unsupported IDCT scale {scale}/8"),
    }
}
pub fn dequantize_and_idct_block_8x8(
    coefficients: &[i16; 64],
    quantization_table: &[u16; 64],
    output_linestride: usize,
    output: &mut [u8],
) {
    if let Some(idct) = crate::jpeg::arch::get_dequantize_and_idct_block_8x8() {
        unsafe {
            return idct(coefficients, quantization_table, output_linestride, output);
        }
    }
    let output = output.chunks_mut(output_linestride);
    dequantize_and_idct_block_8x8_inner(coefficients, quantization_table, output)
}
// The scalar 8x8 IDCT follows stb_image's stbi__idct_block.
fn dequantize_and_idct_block_8x8_inner<'a, I>(
    coefficients: &[i16; 64],
    quantization_table: &[u16; 64],
    output: I,
) where
    I: IntoIterator<Item = &'a mut [u8]>,
    I::IntoIter: ExactSizeIterator<Item = &'a mut [u8]>,
{
    let output = output.into_iter();
    debug_assert!(
        output.len() >= 8,
        "Output iterator has the wrong length: {}",
        output.len()
    );
    let mut temp = [Wrapping(0); 64];
    for i in 0..8 {
        if coefficients[i + 8] == 0
            && coefficients[i + 16] == 0
            && coefficients[i + 24] == 0
            && coefficients[i + 32] == 0
            && coefficients[i + 40] == 0
            && coefficients[i + 48] == 0
            && coefficients[i + 56] == 0
        {
            let dcterm = dequantize(coefficients[i], quantization_table[i]) << 2;
            temp[i] = dcterm;
            temp[i + 8] = dcterm;
            temp[i + 16] = dcterm;
            temp[i + 24] = dcterm;
            temp[i + 32] = dcterm;
            temp[i + 40] = dcterm;
            temp[i + 48] = dcterm;
            temp[i + 56] = dcterm;
        } else {
            let s0 = dequantize(coefficients[i], quantization_table[i]);
            let s1 = dequantize(coefficients[i + 8], quantization_table[i + 8]);
            let s2 = dequantize(coefficients[i + 16], quantization_table[i + 16]);
            let s3 = dequantize(coefficients[i + 24], quantization_table[i + 24]);
            let s4 = dequantize(coefficients[i + 32], quantization_table[i + 32]);
            let s5 = dequantize(coefficients[i + 40], quantization_table[i + 40]);
            let s6 = dequantize(coefficients[i + 48], quantization_table[i + 48]);
            let s7 = dequantize(coefficients[i + 56], quantization_table[i + 56]);
            let Kernel {
                xs: [x0, x1, x2, x3],
                ts: [t0, t1, t2, t3],
            } = kernel([s0, s1, s2, s3, s4, s5, s6, s7], 512);
            temp[i] = (x0 + t3) >> 10;
            temp[i + 56] = (x0 - t3) >> 10;
            temp[i + 8] = (x1 + t2) >> 10;
            temp[i + 48] = (x1 - t2) >> 10;
            temp[i + 16] = (x2 + t1) >> 10;
            temp[i + 40] = (x2 - t1) >> 10;
            temp[i + 24] = (x3 + t0) >> 10;
            temp[i + 32] = (x3 - t0) >> 10;
        }
    }
    for (chunk, output_chunk) in temp.chunks_exact(8).zip(output) {
        let chunk = <&[_; 8]>::try_from(chunk).unwrap();
        const X_SCALE: i32 = 65536 + (128 << 17);
        let output_chunk = &mut output_chunk[..8];
        let (s0, rest) = chunk.split_first().unwrap();
        if *rest == [Wrapping(0); 7] {
            let dcterm = stbi_clamp((stbi_fsh(*s0) + Wrapping(X_SCALE)) >> 17);
            output_chunk[0] = dcterm;
            output_chunk[1] = dcterm;
            output_chunk[2] = dcterm;
            output_chunk[3] = dcterm;
            output_chunk[4] = dcterm;
            output_chunk[5] = dcterm;
            output_chunk[6] = dcterm;
            output_chunk[7] = dcterm;
        } else {
            let Kernel {
                xs: [x0, x1, x2, x3],
                ts: [t0, t1, t2, t3],
            } = kernel(*chunk, X_SCALE);
            output_chunk[0] = stbi_clamp((x0 + t3) >> 17);
            output_chunk[7] = stbi_clamp((x0 - t3) >> 17);
            output_chunk[1] = stbi_clamp((x1 + t2) >> 17);
            output_chunk[6] = stbi_clamp((x1 - t2) >> 17);
            output_chunk[2] = stbi_clamp((x2 + t1) >> 17);
            output_chunk[5] = stbi_clamp((x2 - t1) >> 17);
            output_chunk[3] = stbi_clamp((x3 + t0) >> 17);
            output_chunk[4] = stbi_clamp((x3 - t0) >> 17);
        }
    }
}
struct Kernel {
    xs: [Wrapping<i32>; 4],
    ts: [Wrapping<i32>; 4],
}
#[inline]
fn kernel_x([s0, s2, s4, s6]: [Wrapping<i32>; 4], x_scale: i32) -> [Wrapping<i32>; 4] {
    let (t2, t3);
    {
        let p2 = s2;
        let p3 = s6;
        let p1 = (p2 + p3) * stbi_f2f(0.5411961);
        t2 = p1 + p3 * stbi_f2f(-1.847759065);
        t3 = p1 + p2 * stbi_f2f(0.765366865);
    }
    let (t0, t1);
    {
        let p2 = s0;
        let p3 = s4;
        t0 = stbi_fsh(p2 + p3);
        t1 = stbi_fsh(p2 - p3);
    }
    let x0 = t0 + t3;
    let x3 = t0 - t3;
    let x1 = t1 + t2;
    let x2 = t1 - t2;
    let x_scale = Wrapping(x_scale);
    [x0 + x_scale, x1 + x_scale, x2 + x_scale, x3 + x_scale]
}
#[inline]
fn kernel_t([s1, s3, s5, s7]: [Wrapping<i32>; 4]) -> [Wrapping<i32>; 4] {
    let mut t0 = s7;
    let mut t1 = s5;
    let mut t2 = s3;
    let mut t3 = s1;
    let p3 = t0 + t2;
    let p4 = t1 + t3;
    let p1 = t0 + t3;
    let p2 = t1 + t2;
    let p5 = (p3 + p4) * stbi_f2f(1.175875602);
    t0 *= stbi_f2f(0.298631336);
    t1 *= stbi_f2f(2.053119869);
    t2 *= stbi_f2f(3.072711026);
    t3 *= stbi_f2f(1.501321110);
    let p1 = p5 + p1 * stbi_f2f(-0.899976223);
    let p2 = p5 + p2 * stbi_f2f(-2.562915447);
    let p3 = p3 * stbi_f2f(-1.961570560);
    let p4 = p4 * stbi_f2f(-0.390180644);
    t3 += p1 + p4;
    t2 += p2 + p3;
    t1 += p2 + p4;
    t0 += p1 + p3;
    [t0, t1, t2, t3]
}
#[inline]
fn kernel([s0, s1, s2, s3, s4, s5, s6, s7]: [Wrapping<i32>; 8], x_scale: i32) -> Kernel {
    Kernel {
        xs: kernel_x([s0, s2, s4, s6], x_scale),
        ts: kernel_t([s1, s3, s5, s7]),
    }
}
#[inline(always)]
fn dequantize(c: i16, q: u16) -> Wrapping<i32> {
    Wrapping(i32::from(c) * i32::from(q))
}
// Columns run in four lanes, then a transpose reuses the same layout for
// the row pass. Both stages use wrapping i32 and the scalar rounding biases.
#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "sse4.1")]
unsafe fn idct4_sse41<const S: usize>(c: &[i16], q: &[u16; 64], stride: usize, dst: &mut [u8]) {
    use std::arch::x86_64::*;
    let load = |i: usize| {
        let a = c[i * S..].first_chunk::<4>().unwrap();
        let b = q[i * 8..].first_chunk::<4>().unwrap();
        // SAFETY: both arrays contain exactly eight readable bytes.
        unsafe {
            let x = _mm_cvtepi16_epi32(_mm_loadl_epi64(a.as_ptr().cast()));
            let y = _mm_cvtepu16_epi32(_mm_loadl_epi64(b.as_ptr().cast()));
            _mm_mullo_epi32(x, y)
        }
    };
    let transpose = |[a, b, c, d]: [__m128i; 4]| {
        let ab = _mm_unpacklo_epi32(a, b);
        let cd = _mm_unpacklo_epi32(c, d);
        let hi_ab = _mm_unpackhi_epi32(a, b);
        let hi_cd = _mm_unpackhi_epi32(c, d);
        [
            _mm_unpacklo_epi64(ab, cd),
            _mm_unpackhi_epi64(ab, cd),
            _mm_unpacklo_epi64(hi_ab, hi_cd),
            _mm_unpackhi_epi64(hi_ab, hi_cd),
        ]
    };
    let odd = |a, b| {
        let mul = |v, k| _mm_mullo_epi32(v, _mm_set1_epi32(stbi_f2f(k).0));
        let p = mul(_mm_add_epi32(a, b), 0.541196100);
        (
            _mm_add_epi32(p, mul(b, -1.847759065)),
            _mm_add_epi32(p, mul(a, 0.765366865)),
        )
    };
    let [a, b, c, d] = std::array::from_fn(load);
    let (u, v) = odd(b, d);
    let round = |x| _mm_srai_epi32::<10>(_mm_add_epi32(x, _mm_set1_epi32(512)));
    let e = _mm_slli_epi32::<2>(_mm_add_epi32(a, c));
    let f = _mm_slli_epi32::<2>(_mm_sub_epi32(a, c));
    let [a, b, c, d] = transpose([
        _mm_add_epi32(e, round(v)),
        _mm_add_epi32(f, round(u)),
        _mm_sub_epi32(f, round(u)),
        _mm_sub_epi32(e, round(v)),
    ]);
    let (u, v) = odd(b, d);
    let bias = |x| {
        _mm_add_epi32(
            _mm_slli_epi32::<12>(x),
            _mm_set1_epi32((1 << 16) + (128 << 17)),
        )
    };
    let e = bias(_mm_add_epi32(a, c));
    let f = bias(_mm_sub_epi32(a, c));
    let [a, b, c, d] = transpose(
        [
            _mm_add_epi32(e, v),
            _mm_add_epi32(f, u),
            _mm_sub_epi32(f, u),
            _mm_sub_epi32(e, v),
        ]
        .map(|x| _mm_srai_epi32::<17>(x)),
    );
    let pixels = _mm_packus_epi16(_mm_packs_epi32(a, b), _mm_packs_epi32(c, d));
    let bytes = _mm_cvtsi128_si64(pixels).to_le_bytes();
    dst[..4].copy_from_slice(&bytes[..4]);
    dst[stride..stride + 4].copy_from_slice(&bytes[4..]);
    let bytes = _mm_extract_epi64::<1>(pixels).to_le_bytes();
    dst[2 * stride..2 * stride + 4].copy_from_slice(&bytes[..4]);
    dst[3 * stride..3 * stride + 4].copy_from_slice(&bytes[4..]);
}

// Reduced IDCT follows A Fast Scheme for Image Size Change in the Compressed Domain (2001).
#[inline]
pub(super) fn dequantize_and_idct_block_4x4<const STRIDE: usize>(
    coefficients: &[i16],
    quantization_table: &[u16; 64],
    output_linestride: usize,
    output: &mut [u8],
) {
    debug_assert_eq!(coefficients.len(), STRIDE * STRIDE);
    const CONST_BITS: usize = 12;
    const PASS1_BITS: usize = 2;
    const FINAL_BITS: usize = CONST_BITS + PASS1_BITS + 3;
    // A constant reduced block needs one value. Preserve both wrapping
    // shifts and the final rounding bias for extreme quantization tables.
    if STRIDE == 4 && coefficients[1..] == [0; 15] {
        let dc = dequantize(coefficients[0], quantization_table[0]);
        let bias = Wrapping((1 << (FINAL_BITS - 1)) + (128 << FINAL_BITS));
        let sample = stbi_clamp(((dc << (PASS1_BITS + CONST_BITS)) + bias) >> FINAL_BITS);
        for y in 0..4 {
            let start = y * output_linestride;
            output[start..start + 4].fill(sample);
        }
        return;
    }
    #[cfg(target_arch = "x86_64")]
    if std::is_x86_feature_detected!("sse4.1") {
        // SAFETY: the CPU feature is checked here. The kernel bounds all loads and stores.
        return unsafe {
            idct4_sse41::<STRIDE>(coefficients, quantization_table, output_linestride, output)
        };
    }
    idct4_scalar::<STRIDE>(coefficients, quantization_table, output_linestride, output);
}

#[inline]
fn idct4_scalar<const STRIDE: usize>(
    coefficients: &[i16],
    quantization_table: &[u16; 64],
    output_linestride: usize,
    output: &mut [u8],
) {
    let mut temp = [Wrapping(0i32); 4 * 4];
    const CONST_BITS: usize = 12;
    const PASS1_BITS: usize = 2;
    const FINAL_BITS: usize = CONST_BITS + PASS1_BITS + 3;
    for i in 0..4 {
        let s0 = Wrapping(coefficients[i] as i32 * quantization_table[i + 8 * 0] as i32);
        let s1 = Wrapping(coefficients[i + STRIDE] as i32 * quantization_table[i + 8 * 1] as i32);
        let s2 =
            Wrapping(coefficients[i + STRIDE * 2] as i32 * quantization_table[i + 8 * 2] as i32);
        let s3 =
            Wrapping(coefficients[i + STRIDE * 3] as i32 * quantization_table[i + 8 * 3] as i32);
        let x0 = (s0 + s2) << PASS1_BITS;
        let x2 = (s0 - s2) << PASS1_BITS;
        let p1 = (s1 + s3) * stbi_f2f(0.541196100);
        let t0 = (p1 + s3 * stbi_f2f(-1.847759065) + Wrapping(512)) >> (CONST_BITS - PASS1_BITS);
        let t2 = (p1 + s1 * stbi_f2f(0.765366865) + Wrapping(512)) >> (CONST_BITS - PASS1_BITS);
        temp[i + 4 * 0] = x0 + t2;
        temp[i + 4 * 3] = x0 - t2;
        temp[i + 4 * 1] = x2 + t0;
        temp[i + 4 * 2] = x2 - t0;
    }
    for i in 0..4 {
        let s0 = temp[i * 4 + 0];
        let s1 = temp[i * 4 + 1];
        let s2 = temp[i * 4 + 2];
        let s3 = temp[i * 4 + 3];
        let x0 = (s0 + s2) << CONST_BITS;
        let x2 = (s0 - s2) << CONST_BITS;
        let p1 = (s1 + s3) * stbi_f2f(0.541196100);
        let t0 = p1 + s3 * stbi_f2f(-1.847759065);
        let t2 = p1 + s1 * stbi_f2f(0.765366865);
        let x0 = x0 + Wrapping(1 << (FINAL_BITS - 1)) + Wrapping(128 << FINAL_BITS);
        let x2 = x2 + Wrapping(1 << (FINAL_BITS - 1)) + Wrapping(128 << FINAL_BITS);
        let output = &mut output[i * output_linestride..][..4];
        output[0] = stbi_clamp((x0 + t2) >> FINAL_BITS);
        output[3] = stbi_clamp((x0 - t2) >> FINAL_BITS);
        output[1] = stbi_clamp((x2 + t0) >> FINAL_BITS);
        output[2] = stbi_clamp((x2 - t0) >> FINAL_BITS);
    }
}
#[inline]
pub(super) fn dequantize_and_idct_block_2x2<const STRIDE: usize>(
    coefficients: &[i16],
    quantization_table: &[u16; 64],
    output_linestride: usize,
    output: &mut [u8],
) {
    debug_assert_eq!(coefficients.len(), STRIDE * STRIDE);
    const SCALE_BITS: usize = 3;
    let s00 = Wrapping(coefficients[0] as i32 * quantization_table[8 * 0] as i32);
    let s10 = Wrapping(coefficients[STRIDE] as i32 * quantization_table[8 * 1] as i32);
    let x0 = s00 + s10;
    let x2 = s00 - s10;
    let s01 = Wrapping(coefficients[1] as i32 * quantization_table[8 * 0 + 1] as i32);
    let s11 = Wrapping(coefficients[STRIDE + 1] as i32 * quantization_table[8 * 1 + 1] as i32);
    let x1 = s01 + s11;
    let x3 = s01 - s11;
    let x0 = x0 + Wrapping(1 << (SCALE_BITS - 1)) + Wrapping(128 << SCALE_BITS);
    let x2 = x2 + Wrapping(1 << (SCALE_BITS - 1)) + Wrapping(128 << SCALE_BITS);
    output[0] = stbi_clamp((x0 + x1) >> SCALE_BITS);
    output[1] = stbi_clamp((x0 - x1) >> SCALE_BITS);
    output[output_linestride + 0] = stbi_clamp((x2 + x3) >> SCALE_BITS);
    output[output_linestride + 1] = stbi_clamp((x2 - x3) >> SCALE_BITS);
}
fn dequantize_and_idct_block_1x1(
    coefficients: &[i16; 64],
    quantization_table: &[u16; 64],
    _output_linestride: usize,
    output: &mut [u8],
) {
    debug_assert_eq!(coefficients.len(), 64);
    let s0 = (Wrapping(coefficients[0] as i32 * quantization_table[0] as i32) + Wrapping(128 * 8))
        / Wrapping(8);
    output[0] = stbi_clamp(s0);
}
fn stbi_clamp(x: Wrapping<i32>) -> u8 {
    x.0.max(0).min(255) as u8
}
fn stbi_f2f(x: f32) -> Wrapping<i32> {
    Wrapping((x * 4096.0 + 0.5) as i32)
}
fn stbi_fsh(x: Wrapping<i32>) -> Wrapping<i32> {
    x << 12
}

#[cfg(test)]
#[path = "../../../tests/plain-libs/unit/jpeg/idct.rs"]
mod tests;
