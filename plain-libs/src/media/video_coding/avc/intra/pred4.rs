// Adapted from h264r-common 0.2.0 for in-process video conversion (see SOURCE.json).
use crate::media::video_coding::avc::intra::Intra4x4Mode;
#[derive(Debug, Clone, Copy)]
pub struct Intra4x4Ref {
    pub top: [u8; 8],
    pub left: [u8; 4],
    pub top_left: u8,
    pub has_top: bool,
    pub has_left: bool,
}
#[inline]
const fn avg2(a: u8, b: u8) -> u8 {
    ((a as u16 + b as u16 + 1) >> 1) as u8
}
#[inline]
const fn avg3(a: u8, b: u8, c: u8) -> u8 {
    ((a as u16 + 2 * (b as u16) + c as u16 + 2) >> 2) as u8
}
pub fn predict_4x4(mode: Intra4x4Mode, r: &Intra4x4Ref, dst: &mut [u8], stride: usize) {
    let t = r.top;
    let l = r.left;
    let tl = r.top_left;
    let mut blk = [[0u8; 4]; 4];
    match mode {
        Intra4x4Mode::Vertical => {
            for row in &mut blk {
                row.copy_from_slice(&t[..4]);
            }
        }
        Intra4x4Mode::Horizontal => {
            for (y, row) in blk.iter_mut().enumerate() {
                row.fill(l[y]);
            }
        }
        Intra4x4Mode::Dc => {
            let dc = match (r.has_top, r.has_left) {
                (true, true) => {
                    let s: u16 = t[..4].iter().chain(l.iter()).map(|&v| u16::from(v)).sum();
                    ((s + 4) >> 3) as u8
                }
                (true, false) => {
                    let s: u16 = t[..4].iter().map(|&v| u16::from(v)).sum();
                    ((s + 2) >> 2) as u8
                }
                (false, true) => {
                    let s: u16 = l.iter().map(|&v| u16::from(v)).sum();
                    ((s + 2) >> 2) as u8
                }
                (false, false) => 128,
            };
            for row in &mut blk {
                row.fill(dc);
            }
        }
        Intra4x4Mode::DiagonalDownLeft => {
            for (y, row) in blk.iter_mut().enumerate() {
                for (x, px) in row.iter_mut().enumerate() {
                    let i = x + y;
                    *px = if x == 3 && y == 3 {
                        avg3(t[6], t[7], t[7])
                    } else {
                        avg3(t[i], t[i + 1], t[i + 2])
                    };
                }
            }
        }
        Intra4x4Mode::DiagonalDownRight => {
            let d = [
                avg3(l[3], l[2], l[1]),
                avg3(l[2], l[1], l[0]),
                avg3(l[1], l[0], tl),
                avg3(l[0], tl, t[0]),
                avg3(tl, t[0], t[1]),
                avg3(t[0], t[1], t[2]),
                avg3(t[1], t[2], t[3]),
            ];
            for (y, row) in blk.iter_mut().enumerate() {
                for (x, px) in row.iter_mut().enumerate() {
                    *px = d[3 + x - y];
                }
            }
        }
        Intra4x4Mode::VerticalRight => {
            let vr0 = avg2(tl, t[0]);
            let vr1 = avg2(t[0], t[1]);
            let vr2 = avg2(t[1], t[2]);
            let vr3 = avg2(t[2], t[3]);
            let vr4 = avg3(l[0], tl, t[0]);
            let vr5 = avg3(tl, t[0], t[1]);
            let vr6 = avg3(t[0], t[1], t[2]);
            let vr7 = avg3(t[1], t[2], t[3]);
            let vr8 = avg3(tl, l[0], l[1]);
            let vr9 = avg3(l[0], l[1], l[2]);
            blk[0] = [vr0, vr1, vr2, vr3];
            blk[1] = [vr4, vr5, vr6, vr7];
            blk[2] = [vr8, vr0, vr1, vr2];
            blk[3] = [vr9, vr4, vr5, vr6];
        }
        Intra4x4Mode::HorizontalDown => {
            let hd0 = avg2(tl, l[0]);
            let hd1 = avg3(l[0], tl, t[0]);
            let hd2 = avg3(tl, t[0], t[1]);
            let hd3 = avg3(t[0], t[1], t[2]);
            let hd4 = avg2(l[0], l[1]);
            let hd5 = avg3(tl, l[0], l[1]);
            let hd6 = avg2(l[1], l[2]);
            let hd7 = avg3(l[0], l[1], l[2]);
            let hd8 = avg2(l[2], l[3]);
            let hd9 = avg3(l[1], l[2], l[3]);
            blk[0] = [hd0, hd1, hd2, hd3];
            blk[1] = [hd4, hd5, hd0, hd1];
            blk[2] = [hd6, hd7, hd4, hd5];
            blk[3] = [hd8, hd9, hd6, hd7];
        }
        Intra4x4Mode::VerticalLeft => {
            for (y, row) in blk.iter_mut().enumerate() {
                for (x, px) in row.iter_mut().enumerate() {
                    let i = x + (y >> 1);
                    *px = if (y & 1) == 0 {
                        avg2(t[i], t[i + 1])
                    } else {
                        avg3(t[i], t[i + 1], t[i + 2])
                    };
                }
            }
        }
        Intra4x4Mode::HorizontalUp => {
            let hu0 = avg2(l[0], l[1]);
            let hu1 = avg3(l[0], l[1], l[2]);
            let hu2 = avg2(l[1], l[2]);
            let hu3 = avg3(l[1], l[2], l[3]);
            let hu4 = avg2(l[2], l[3]);
            let hu5 = avg3(l[2], l[3], l[3]);
            let hu6 = l[3];
            blk[0] = [hu0, hu1, hu2, hu3];
            blk[1] = [hu2, hu3, hu4, hu5];
            blk[2] = [hu4, hu5, hu6, hu6];
            blk[3] = [hu6, hu6, hu6, hu6];
        }
    }
    for (y, row) in blk.iter().enumerate() {
        dst[y * stride..y * stride + 4].copy_from_slice(row);
    }
}
