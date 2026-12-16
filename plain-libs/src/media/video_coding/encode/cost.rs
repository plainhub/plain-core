// Adapted from h264r-encoder 0.2.0 for in-process video conversion (see SOURCE.json).
#[must_use]
pub fn sad_block(
    src: &[u8],
    src_stride: usize,
    pred: &[u8],
    pred_stride: usize,
    bw: usize,
    bh: usize,
) -> u32 {
    let mut sum = 0u32;
    for r in 0..bh {
        let s = &src[r * src_stride..r * src_stride + bw];
        let p = &pred[r * pred_stride..r * pred_stride + bw];
        for (&a, &b) in s.iter().zip(p.iter()) {
            sum += u32::from(a.abs_diff(b));
        }
    }
    sum
}
#[must_use]
pub fn satd_4x4(src: &[u8], src_stride: usize, pred: &[u8], pred_stride: usize) -> u32 {
    satd_4x4_scalar(src, src_stride, pred, pred_stride)
}
fn satd_4x4_scalar(src: &[u8], src_stride: usize, pred: &[u8], pred_stride: usize) -> u32 {
    let mut tmp = [[0i32; 4]; 4];
    for r in 0..4 {
        let s = &src[r * src_stride..r * src_stride + 4];
        let p = &pred[r * pred_stride..r * pred_stride + 4];
        let d0 = i32::from(s[0]) - i32::from(p[0]);
        let d1 = i32::from(s[1]) - i32::from(p[1]);
        let d2 = i32::from(s[2]) - i32::from(p[2]);
        let d3 = i32::from(s[3]) - i32::from(p[3]);
        let a0 = d0 + d2;
        let a1 = d1 + d3;
        let a2 = d0 - d2;
        let a3 = d1 - d3;
        tmp[r][0] = a0 + a1;
        tmp[r][1] = a2 + a3;
        tmp[r][2] = a0 - a1;
        tmp[r][3] = a2 - a3;
    }
    let mut satd = 0u32;
    for c in 0..4 {
        let a0 = tmp[0][c] + tmp[2][c];
        let a1 = tmp[1][c] + tmp[3][c];
        let a2 = tmp[0][c] - tmp[2][c];
        let a3 = tmp[1][c] - tmp[3][c];
        satd += (a0 + a1).unsigned_abs();
        satd += (a2 + a3).unsigned_abs();
        satd += (a0 - a1).unsigned_abs();
        satd += (a2 - a3).unsigned_abs();
    }
    (satd + 1) >> 1
}
#[must_use]
pub fn satd_8x8(src: &[u8], src_stride: usize, pred: &[u8], pred_stride: usize) -> u32 {
    let mut sum = 0u32;
    for by in [0usize, 4] {
        for bx in [0usize, 4] {
            sum += satd_4x4(
                &src[by * src_stride + bx..],
                src_stride,
                &pred[by * pred_stride + bx..],
                pred_stride,
            );
        }
    }
    sum
}
#[must_use]
pub fn satd_16x16(src: &[u8], src_stride: usize, pred: &[u8], pred_stride: usize) -> u32 {
    let mut sum = 0u32;
    for by in (0..16usize).step_by(4) {
        for bx in (0..16usize).step_by(4) {
            sum += satd_4x4(
                &src[by * src_stride + bx..],
                src_stride,
                &pred[by * pred_stride + bx..],
                pred_stride,
            );
        }
    }
    sum
}
#[must_use]
pub const fn lambda_motion(qp: u8) -> u32 {
    const TABLE: [u32; 52] = [
        1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 4, 4, 4, 5, 6, 6, 7,
        8, 9, 10, 11, 13, 14, 16, 18, 20, 23, 25, 29, 32, 36, 40, 45, 51, 57, 64, 72, 81, 91,
    ];
    let idx = if qp > 51 { 51 } else { qp as usize };
    TABLE[idx]
}
