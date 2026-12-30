use std::arch::aarch64::*;

#[inline]
pub(super) fn projection_tile(left: &[[f32; 8]], right: &[[f32; 8]]) -> [[f32; 8]; 8] {
    #[cfg(test)]
    super::tests::NEON_TILES.set(super::tests::NEON_TILES.get() + 1);
    // SAFETY: NEON is enabled and each load and store spans exactly eight floats.
    unsafe {
        let mut sums = [[vdupq_n_f32(0.); 2]; 8];
        for (x, y) in left.iter().zip(right) {
            let a = vld1q_f32_x2(x.as_ptr());
            let b = vld1q_f32_x2(y.as_ptr());
            for (rows, v) in sums.chunks_exact_mut(4).zip([a.0, a.1]) {
                for (j, w) in [b.0, b.1].into_iter().enumerate() {
                    rows[0][j] = vfmaq_laneq_f32::<0>(rows[0][j], w, v);
                    rows[1][j] = vfmaq_laneq_f32::<1>(rows[1][j], w, v);
                    rows[2][j] = vfmaq_laneq_f32::<2>(rows[2][j], w, v);
                    rows[3][j] = vfmaq_laneq_f32::<3>(rows[3][j], w, v);
                }
            }
        }
        let mut out = [[0.; 8]; 8];
        for (row, [lo, hi]) in out.iter_mut().zip(sums) {
            vst1q_f32_x2(row.as_mut_ptr(), float32x4x2_t(lo, hi));
        }
        out
    }
}
