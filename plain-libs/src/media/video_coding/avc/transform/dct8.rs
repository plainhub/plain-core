// Adapted from h264r-common 0.2.0 for in-process video conversion (see SOURCE.json).
#[must_use]
pub fn forward_8x8(input: &[i16; 64]) -> [i32; 64] {
    let mut tmp = [0i32; 64];
    for row in 0..8 {
        let i = row * 8;
        let s: [i32; 8] = [
            i32::from(input[i]),
            i32::from(input[i + 1]),
            i32::from(input[i + 2]),
            i32::from(input[i + 3]),
            i32::from(input[i + 4]),
            i32::from(input[i + 5]),
            i32::from(input[i + 6]),
            i32::from(input[i + 7]),
        ];
        let t = fwd_1d_8(s);
        tmp[i..i + 8].copy_from_slice(&t);
    }
    let mut out = [0i32; 64];
    for col in 0..8 {
        let s = [
            tmp[col],
            tmp[col + 8],
            tmp[col + 16],
            tmp[col + 24],
            tmp[col + 32],
            tmp[col + 40],
            tmp[col + 48],
            tmp[col + 56],
        ];
        let t = fwd_1d_8(s);
        for row in 0..8 {
            out[row * 8 + col] = t[row];
        }
    }
    out
}
#[inline]
fn fwd_1d_8(x: [i32; 8]) -> [i32; 8] {
    let a0 = x[0] + x[7];
    let a1 = x[1] + x[6];
    let a2 = x[2] + x[5];
    let a3 = x[3] + x[4];
    let b0 = a0 + a3;
    let b1 = a1 + a2;
    let b2 = a0 - a3;
    let b3 = a1 - a2;
    let a4 = x[0] - x[7];
    let a5 = x[1] - x[6];
    let a6 = x[2] - x[5];
    let a7 = x[3] - x[4];
    let b4 = a5 + a6 + ((a4 >> 1) + a4);
    let b5 = a4 - a7 - ((a6 >> 1) + a6);
    let b6 = a4 + a7 - ((a5 >> 1) + a5);
    let b7 = a5 - a6 + ((a7 >> 1) + a7);
    [
        b0 + b1,
        b4 + (b7 >> 2),
        b2 + (b3 >> 1),
        b5 + (b6 >> 2),
        b0 - b1,
        b6 - (b5 >> 2),
        (b2 >> 1) - b3,
        (b4 >> 2) - b7,
    ]
}
#[must_use]
pub fn inverse_8x8(coeffs: &[i32; 64]) -> [i16; 64] {
    let mut tmp = [0i32; 64];
    for row in 0..8 {
        let i = row * 8;
        let c = [
            coeffs[i],
            coeffs[i + 1],
            coeffs[i + 2],
            coeffs[i + 3],
            coeffs[i + 4],
            coeffs[i + 5],
            coeffs[i + 6],
            coeffs[i + 7],
        ];
        let t = inv_1d_8(c);
        tmp[i..i + 8].copy_from_slice(&t);
    }
    let mut out = [0i16; 64];
    for col in 0..8 {
        let t = [
            tmp[col],
            tmp[col + 8],
            tmp[col + 16],
            tmp[col + 24],
            tmp[col + 32],
            tmp[col + 40],
            tmp[col + 48],
            tmp[col + 56],
        ];
        let v = inv_1d_8(t);
        for row in 0..8 {
            out[row * 8 + col] = ((v[row] + 32) >> 6).clamp(-512, 511) as i16;
        }
    }
    out
}
#[inline]
fn inv_1d_8(c: [i32; 8]) -> [i32; 8] {
    let e0 = c[0] + c[4];
    let e2 = c[0] - c[4];
    let e4 = (c[2] >> 1) - c[6];
    let e6 = c[2] + (c[6] >> 1);
    let f0 = e0 + e6;
    let f2 = e2 + e4;
    let f4 = e2 - e4;
    let f6 = e0 - e6;
    let a1 = c[5] - c[3] - c[7] - (c[7] >> 1);
    let a3 = c[1] + c[7] - c[3] - (c[3] >> 1);
    let a5 = -c[1] + c[7] + c[5] + (c[5] >> 1);
    let a7 = c[3] + c[5] + c[1] + (c[1] >> 1);
    let b1 = a1 + (a7 >> 2);
    let b3 = a3 + (a5 >> 2);
    let b5 = (a3 >> 2) - a5;
    let b7 = a7 - (a1 >> 2);
    [
        f0 + b7,
        f2 + b5,
        f4 + b3,
        f6 + b1,
        f6 - b1,
        f4 - b3,
        f2 - b5,
        f0 - b7,
    ]
}
pub fn add_residual_8x8(dst: &mut [u8], stride: usize, residual: &[i16; 64]) {
    for row in 0..8 {
        let row_slice = &mut dst[row * stride..row * stride + 8];
        for col in 0..8 {
            let sum = i16::from(row_slice[col]) + residual[row * 8 + col];
            row_slice[col] = sum.clamp(0, 255) as u8;
        }
    }
}
