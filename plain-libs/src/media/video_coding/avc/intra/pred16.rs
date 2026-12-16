// Adapted from h264r-common 0.2.0 for in-process video conversion (see SOURCE.json).
use crate::media::video_coding::avc::intra::Intra16x16Mode;
#[derive(Debug, Clone, Copy)]
pub struct Intra16x16Ref {
    pub top: [u8; 16],
    pub left: [u8; 16],
    pub top_left: u8,
    pub has_top: bool,
    pub has_left: bool,
}
pub fn predict_16x16(mode: Intra16x16Mode, r: &Intra16x16Ref, dst: &mut [u8], stride: usize) {
    match mode {
        Intra16x16Mode::Vertical => {
            for y in 0..16 {
                dst[y * stride..y * stride + 16].copy_from_slice(&r.top);
            }
        }
        Intra16x16Mode::Horizontal => {
            for y in 0..16 {
                dst[y * stride..y * stride + 16].fill(r.left[y]);
            }
        }
        Intra16x16Mode::Dc => {
            let dc = match (r.has_top, r.has_left) {
                (true, true) => {
                    let s: u32 = r
                        .top
                        .iter()
                        .chain(r.left.iter())
                        .map(|&v| u32::from(v))
                        .sum();
                    ((s + 16) >> 5) as u8
                }
                (true, false) => {
                    let s: u32 = r.top.iter().map(|&v| u32::from(v)).sum();
                    ((s + 8) >> 4) as u8
                }
                (false, true) => {
                    let s: u32 = r.left.iter().map(|&v| u32::from(v)).sum();
                    ((s + 8) >> 4) as u8
                }
                (false, false) => 128,
            };
            for y in 0..16 {
                dst[y * stride..y * stride + 16].fill(dc);
            }
        }
        Intra16x16Mode::Plane => {
            let mut h = 0i32;
            let mut v = 0i32;
            for x in 0..7usize {
                let k = (x + 1) as i32;
                h += k * (i32::from(r.top[8 + x]) - i32::from(r.top[6 - x]));
                v += k * (i32::from(r.left[8 + x]) - i32::from(r.left[6 - x]));
            }
            h += 8 * (i32::from(r.top[15]) - i32::from(r.top_left));
            v += 8 * (i32::from(r.left[15]) - i32::from(r.top_left));
            let a = 16 * (i32::from(r.left[15]) + i32::from(r.top[15]));
            let b = (5 * h + 32) >> 6;
            let c = (5 * v + 32) >> 6;
            for y in 0..16 {
                let row = &mut dst[y * stride..y * stride + 16];
                for (x, px) in row.iter_mut().enumerate() {
                    let val = (a + b * (x as i32 - 7) + c * (y as i32 - 7) + 16) >> 5;
                    *px = val.clamp(0, 255) as u8;
                }
            }
        }
    }
}
