use std::arch::aarch64::*;

pub(super) fn convert<T: Copy, U: Default + Copy>(
    src: &[T],
    vector: impl Fn(&[T; 8], &mut [U; 8]),
    scalar: impl Fn(T) -> U,
) -> Vec<U> {
    let mut out = vec![U::default(); src.len()];
    let (blocks, tail) = src.as_chunks::<8>();
    let (dst, rest) = out.as_chunks_mut::<8>();
    for (input, output) in blocks.iter().zip(dst) {
        vector(input, output);
    }
    for (&x, y) in tail.iter().zip(rest) {
        *y = scalar(x);
    }
    out
}

#[inline]
pub(super) fn widen(x: &[u16; 8], y: &mut [f32; 8]) {
    #[cfg(test)]
    tests::BLOCKS.set(tests::BLOCKS.get() + 1);
    // SAFETY: NEON is enabled and both arrays contain eight elements.
    unsafe {
        let v = vreinterpretq_f16_u16(vld1q_u16(x.as_ptr()));
        let lo = vcvt_f32_f16(vget_low_f16(v));
        let hi = vcvt_high_f32_f16(v);
        vst1q_f32_x2(y.as_mut_ptr(), float32x4x2_t(lo, hi));
    }
}

#[inline]
pub(super) fn narrow(x: &[f32; 8], y: &mut [u16; 8]) {
    #[cfg(test)]
    tests::BLOCKS.set(tests::BLOCKS.get() + 1);
    // SAFETY: NEON is enabled and both arrays contain eight elements.
    unsafe {
        let v = vld1q_f32_x2(x.as_ptr());
        let half = vcvt_high_f16_f32(vcvt_f16_f32(v.0), v.1);
        vst1q_u16(y.as_mut_ptr(), vreinterpretq_u16_f16(half));
    }
}

#[cfg(test)]
#[path = "../../../../tests/plain-libs/unit/ai_image_search/tract/half_neon.rs"]
mod tests;
