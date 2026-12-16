// Adapted from h264r-common 0.2.0 for in-process video conversion (see SOURCE.json).
pub fn mc_chroma(
    ref_c: &[u8],
    ref_stride: usize,
    ref_w: usize,
    ref_h: usize,
    x_epel: i32,
    y_epel: i32,
    bw: usize,
    bh: usize,
    dst: &mut [u8],
    dst_stride: usize,
) {
    let iw = ref_w as i32;
    let ih = ref_h as i32;
    let ix = x_epel.div_euclid(8);
    let iy = y_epel.div_euclid(8);
    let dx = x_epel.rem_euclid(8);
    let dy = y_epel.rem_euclid(8);
    let w00 = (8 - dx) * (8 - dy);
    let w10 = dx * (8 - dy);
    let w01 = (8 - dx) * dy;
    let w11 = dx * dy;
    for r in 0..bh {
        let y0 = (iy + r as i32).clamp(0, ih - 1) as usize;
        let y1 = (iy + r as i32 + 1).clamp(0, ih - 1) as usize;
        let dst_row = &mut dst[r * dst_stride..r * dst_stride + bw];
        for (c, out) in dst_row.iter_mut().enumerate() {
            let x0 = (ix + c as i32).clamp(0, iw - 1) as usize;
            let x1 = (ix + c as i32 + 1).clamp(0, iw - 1) as usize;
            let a = i32::from(ref_c[y0 * ref_stride + x0]);
            let b = i32::from(ref_c[y0 * ref_stride + x1]);
            let d = i32::from(ref_c[y1 * ref_stride + x0]);
            let e = i32::from(ref_c[y1 * ref_stride + x1]);
            *out = ((w00 * a + w10 * b + w01 * d + w11 * e + 32) >> 6) as u8;
        }
    }
}
