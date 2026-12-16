// Adapted from h264r-common 0.2.0 for in-process video conversion (see SOURCE.json).
const ALPHA_TABLE: [i32; 52] = [
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 4, 4, 5, 6, 7, 8, 9, 10, 12, 13, 15, 17, 20,
    22, 25, 28, 32, 36, 40, 45, 50, 56, 63, 71, 80, 90, 101, 113, 127, 144, 162, 182, 203, 226,
    255, 255,
];
const BETA_TABLE: [i32; 52] = [
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 2, 2, 2, 3, 3, 3, 3, 4, 4, 4, 6, 6, 7, 7, 8, 8,
    9, 9, 10, 10, 11, 11, 12, 12, 13, 13, 14, 14, 15, 15, 16, 16, 17, 17, 18, 18,
];
const TC0_TABLE: [[i32; 3]; 52] = [
    [0, 0, 0],
    [0, 0, 0],
    [0, 0, 0],
    [0, 0, 0],
    [0, 0, 0],
    [0, 0, 0],
    [0, 0, 0],
    [0, 0, 0],
    [0, 0, 0],
    [0, 0, 0],
    [0, 0, 0],
    [0, 0, 0],
    [0, 0, 0],
    [0, 0, 0],
    [0, 0, 0],
    [0, 0, 0],
    [0, 0, 0],
    [0, 0, 1],
    [0, 0, 1],
    [0, 0, 1],
    [0, 0, 1],
    [0, 1, 1],
    [0, 1, 1],
    [1, 1, 1],
    [1, 1, 1],
    [1, 1, 1],
    [1, 1, 1],
    [1, 1, 2],
    [1, 1, 2],
    [1, 1, 2],
    [1, 1, 2],
    [1, 2, 3],
    [1, 2, 3],
    [2, 2, 3],
    [2, 2, 4],
    [2, 3, 4],
    [2, 3, 4],
    [3, 3, 5],
    [3, 4, 6],
    [3, 4, 6],
    [4, 5, 7],
    [4, 5, 8],
    [4, 6, 9],
    [5, 7, 10],
    [6, 8, 11],
    [6, 8, 13],
    [7, 10, 14],
    [8, 11, 16],
    [9, 12, 18],
    [10, 13, 20],
    [11, 15, 23],
    [13, 17, 25],
];
#[inline]
fn filter_luma_sample(s: &mut [u8; 8], bs: u8, alpha: i32, beta: i32, tc0: i32) {
    let p3 = i32::from(s[0]);
    let p2 = i32::from(s[1]);
    let p1 = i32::from(s[2]);
    let p0 = i32::from(s[3]);
    let q0 = i32::from(s[4]);
    let q1 = i32::from(s[5]);
    let q2 = i32::from(s[6]);
    let q3 = i32::from(s[7]);
    if (p0 - q0).abs() >= alpha || (p1 - p0).abs() >= beta || (q1 - q0).abs() >= beta {
        return;
    }
    let ap = (p2 - p0).abs() < beta;
    let aq = (q2 - q0).abs() < beta;
    if bs == 4 {
        let small_gap = (p0 - q0).abs() < ((alpha >> 2) + 2);
        if ap && small_gap {
            s[3] = ((p2 + 2 * p1 + 2 * p0 + 2 * q0 + q1 + 4) >> 3) as u8;
            s[2] = ((p2 + p1 + p0 + q0 + 2) >> 2) as u8;
            s[1] = ((2 * p3 + 3 * p2 + p1 + p0 + q0 + 4) >> 3) as u8;
        } else {
            s[3] = ((2 * p1 + p0 + q1 + 2) >> 2) as u8;
        }
        if aq && small_gap {
            s[4] = ((p1 + 2 * p0 + 2 * q0 + 2 * q1 + q2 + 4) >> 3) as u8;
            s[5] = ((p0 + q0 + q1 + q2 + 2) >> 2) as u8;
            s[6] = ((2 * q3 + 3 * q2 + q1 + q0 + p0 + 4) >> 3) as u8;
        } else {
            s[4] = ((2 * q1 + q0 + p1 + 2) >> 2) as u8;
        }
    } else {
        let tc = tc0 + i32::from(ap) + i32::from(aq);
        let delta = (((q0 - p0) << 2) + (p1 - q1) + 4) >> 3;
        let delta = delta.clamp(-tc, tc);
        s[3] = (p0 + delta).clamp(0, 255) as u8;
        s[4] = (q0 - delta).clamp(0, 255) as u8;
        if ap {
            let dp = ((p2 + ((p0 + q0 + 1) >> 1) - (p1 << 1)) >> 1).clamp(-tc0, tc0);
            s[2] = (p1 + dp).clamp(0, 255) as u8;
        }
        if aq {
            let dq = ((q2 + ((p0 + q0 + 1) >> 1) - (q1 << 1)) >> 1).clamp(-tc0, tc0);
            s[5] = (q1 + dq).clamp(0, 255) as u8;
        }
    }
}
#[inline]
fn filter_chroma_sample(s: &mut [u8; 4], bs: u8, alpha: i32, beta: i32, tc0: i32) {
    let p1 = i32::from(s[0]);
    let p0 = i32::from(s[1]);
    let q0 = i32::from(s[2]);
    let q1 = i32::from(s[3]);
    if (p0 - q0).abs() >= alpha || (p1 - p0).abs() >= beta || (q1 - q0).abs() >= beta {
        return;
    }
    if bs == 4 {
        s[1] = ((2 * p1 + p0 + q1 + 2) >> 2) as u8;
        s[2] = ((2 * q1 + q0 + p1 + 2) >> 2) as u8;
    } else {
        let tc = tc0 + 1;
        let delta = ((((q0 - p0) << 2) + (p1 - q1) + 4) >> 3).clamp(-tc, tc);
        s[1] = (p0 + delta).clamp(0, 255) as u8;
        s[2] = (q0 - delta).clamp(0, 255) as u8;
    }
}
pub fn deblock_luma_edge_v(
    plane: &mut [u8],
    stride: usize,
    x: usize,
    y: usize,
    bs: u8,
    qp_av: u8,
    alpha_offset: i8,
    beta_offset: i8,
) {
    if bs == 0 || x < 4 {
        return;
    }
    let idx_a = (i32::from(qp_av) + i32::from(alpha_offset)).clamp(0, 51) as usize;
    let idx_b = (i32::from(qp_av) + i32::from(beta_offset)).clamp(0, 51) as usize;
    let alpha = ALPHA_TABLE[idx_a];
    let beta = BETA_TABLE[idx_b];
    let tc0 = if bs < 4 {
        TC0_TABLE[idx_a][(bs - 1) as usize]
    } else {
        0
    };
    for row in 0..4 {
        let base = (y + row) * stride + x - 4;
        let mut s = [0u8; 8];
        s.copy_from_slice(&plane[base..base + 8]);
        filter_luma_sample(&mut s, bs, alpha, beta, tc0);
        plane[base..base + 8].copy_from_slice(&s);
    }
}
pub fn deblock_luma_edge_h(
    plane: &mut [u8],
    stride: usize,
    x: usize,
    y: usize,
    bs: u8,
    qp_av: u8,
    alpha_offset: i8,
    beta_offset: i8,
) {
    if bs == 0 || y < 4 {
        return;
    }
    let idx_a = (i32::from(qp_av) + i32::from(alpha_offset)).clamp(0, 51) as usize;
    let idx_b = (i32::from(qp_av) + i32::from(beta_offset)).clamp(0, 51) as usize;
    let alpha = ALPHA_TABLE[idx_a];
    let beta = BETA_TABLE[idx_b];
    let tc0 = if bs < 4 {
        TC0_TABLE[idx_a][(bs - 1) as usize]
    } else {
        0
    };
    for col in 0..4 {
        let cx = x + col;
        let mut s = [0u8; 8];
        for (k, slot) in s.iter_mut().enumerate() {
            *slot = plane[(y - 4 + k) * stride + cx];
        }
        filter_luma_sample(&mut s, bs, alpha, beta, tc0);
        for (k, &val) in s.iter().enumerate() {
            plane[(y - 4 + k) * stride + cx] = val;
        }
    }
}
pub fn deblock_chroma_edge_v(
    plane: &mut [u8],
    stride: usize,
    x: usize,
    y: usize,
    bs: u8,
    qp_c_av: u8,
    alpha_offset: i8,
    beta_offset: i8,
) {
    if bs == 0 || x < 2 {
        return;
    }
    let idx_a = (i32::from(qp_c_av) + i32::from(alpha_offset)).clamp(0, 51) as usize;
    let idx_b = (i32::from(qp_c_av) + i32::from(beta_offset)).clamp(0, 51) as usize;
    let alpha = ALPHA_TABLE[idx_a];
    let beta = BETA_TABLE[idx_b];
    let tc0 = if bs < 4 {
        TC0_TABLE[idx_a][(bs - 1) as usize]
    } else {
        0
    };
    for row in 0..2 {
        let base = (y + row) * stride + x - 2;
        let mut s = [0u8; 4];
        s.copy_from_slice(&plane[base..base + 4]);
        filter_chroma_sample(&mut s, bs, alpha, beta, tc0);
        plane[base..base + 4].copy_from_slice(&s);
    }
}
pub fn deblock_chroma_edge_h(
    plane: &mut [u8],
    stride: usize,
    x: usize,
    y: usize,
    bs: u8,
    qp_c_av: u8,
    alpha_offset: i8,
    beta_offset: i8,
) {
    if bs == 0 || y < 2 {
        return;
    }
    let idx_a = (i32::from(qp_c_av) + i32::from(alpha_offset)).clamp(0, 51) as usize;
    let idx_b = (i32::from(qp_c_av) + i32::from(beta_offset)).clamp(0, 51) as usize;
    let alpha = ALPHA_TABLE[idx_a];
    let beta = BETA_TABLE[idx_b];
    let tc0 = if bs < 4 {
        TC0_TABLE[idx_a][(bs - 1) as usize]
    } else {
        0
    };
    for col in 0..2 {
        let cx = x + col;
        let mut s = [
            plane[(y - 2) * stride + cx],
            plane[(y - 1) * stride + cx],
            plane[y * stride + cx],
            plane[(y + 1) * stride + cx],
        ];
        filter_chroma_sample(&mut s, bs, alpha, beta, tc0);
        for (k, &val) in s.iter().enumerate() {
            plane[(y - 2 + k) * stride + cx] = val;
        }
    }
}
