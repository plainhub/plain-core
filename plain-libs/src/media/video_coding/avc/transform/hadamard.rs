// Adapted from h264r-common 0.2.0 for in-process video conversion (see SOURCE.json).
#[must_use]
pub fn forward_hadamard_4x4(dc: &[i32; 16]) -> [i32; 16] {
    let mut tmp = [0i32; 16];
    for row in 0..4 {
        let i = row * 4;
        let a0 = dc[i] + dc[i + 3];
        let a1 = dc[i + 1] + dc[i + 2];
        let a2 = dc[i + 1] - dc[i + 2];
        let a3 = dc[i] - dc[i + 3];
        tmp[i] = a0 + a1;
        tmp[i + 1] = a3 + a2;
        tmp[i + 2] = a0 - a1;
        tmp[i + 3] = a3 - a2;
    }
    let mut out = [0i32; 16];
    for col in 0..4 {
        let a0 = tmp[col] + tmp[col + 12];
        let a1 = tmp[col + 4] + tmp[col + 8];
        let a2 = tmp[col + 4] - tmp[col + 8];
        let a3 = tmp[col] - tmp[col + 12];
        out[col] = (a0 + a1) >> 1;
        out[col + 4] = (a3 + a2) >> 1;
        out[col + 8] = (a0 - a1) >> 1;
        out[col + 12] = (a3 - a2) >> 1;
    }
    out
}
#[must_use]
pub fn inverse_hadamard_4x4(dc: &[i32; 16]) -> [i32; 16] {
    let mut tmp = [0i32; 16];
    for row in 0..4 {
        let i = row * 4;
        let a0 = dc[i] + dc[i + 2];
        let a1 = dc[i] - dc[i + 2];
        let a2 = dc[i + 1] - dc[i + 3];
        let a3 = dc[i + 1] + dc[i + 3];
        tmp[i] = a0 + a3;
        tmp[i + 1] = a1 + a2;
        tmp[i + 2] = a1 - a2;
        tmp[i + 3] = a0 - a3;
    }
    let mut out = [0i32; 16];
    for col in 0..4 {
        let a0 = tmp[col] + tmp[col + 8];
        let a1 = tmp[col] - tmp[col + 8];
        let a2 = tmp[col + 4] - tmp[col + 12];
        let a3 = tmp[col + 4] + tmp[col + 12];
        out[col] = a0 + a3;
        out[col + 4] = a1 + a2;
        out[col + 8] = a1 - a2;
        out[col + 12] = a0 - a3;
    }
    out
}
#[must_use]
pub const fn hadamard_2x2(dc: &[i32; 4]) -> [i32; 4] {
    let a = dc[0] + dc[1];
    let b = dc[0] - dc[1];
    let c = dc[2] + dc[3];
    let d = dc[2] - dc[3];
    [a + c, b + d, a - c, b - d]
}
