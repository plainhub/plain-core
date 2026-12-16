// Adapted from h264r-common 0.2.0 for in-process video conversion (see SOURCE.json).
use crate::media::video_coding::avc::intra::Intra4x4Mode;
#[derive(Debug, Clone, Copy)]
pub struct Intra8x8Ref {
    pub top: [u8; 16],
    pub left: [u8; 8],
    pub top_left: u8,
    pub has_top: bool,
    pub has_left: bool,
    pub has_top_left: bool,
}
#[inline]
const fn avg2(a: u8, b: u8) -> u8 {
    ((a as u16 + b as u16 + 1) >> 1) as u8
}
#[inline]
const fn avg3(a: u8, b: u8, c: u8) -> u8 {
    ((a as u16 + 2 * (b as u16) + c as u16 + 2) >> 2) as u8
}
fn filter_ref_8x8(r: &Intra8x8Ref) -> ([u8; 16], [u8; 8], u8) {
    let mut t = r.top;
    let mut l = r.left;
    let mut tl = r.top_left;
    if r.has_top {
        t[0] = if r.has_top_left {
            avg3(r.top_left, r.top[0], r.top[1])
        } else {
            ((3 * u16::from(r.top[0]) + u16::from(r.top[1]) + 2) >> 2) as u8
        };
        for x in 1..15 {
            t[x] = avg3(r.top[x - 1], r.top[x], r.top[x + 1]);
        }
        t[15] = ((u16::from(r.top[14]) + 3 * u16::from(r.top[15]) + 2) >> 2) as u8;
    }
    if r.has_left {
        l[0] = if r.has_top_left {
            avg3(r.top_left, r.left[0], r.left[1])
        } else {
            ((3 * u16::from(r.left[0]) + u16::from(r.left[1]) + 2) >> 2) as u8
        };
        for y in 1..7 {
            l[y] = avg3(r.left[y - 1], r.left[y], r.left[y + 1]);
        }
        l[7] = ((u16::from(r.left[6]) + 3 * u16::from(r.left[7]) + 2) >> 2) as u8;
    }
    if r.has_top_left {
        tl = match (r.has_top, r.has_left) {
            (true, true) => avg3(r.left[0], r.top_left, r.top[0]),
            (true, false) => ((3 * u16::from(r.top_left) + u16::from(r.top[0]) + 2) >> 2) as u8,
            (false, true) => ((3 * u16::from(r.top_left) + u16::from(r.left[0]) + 2) >> 2) as u8,
            (false, false) => r.top_left,
        };
    }
    (t, l, tl)
}
pub fn predict_8x8(mode: Intra4x4Mode, r: &Intra8x8Ref, dst: &mut [u8], stride: usize) {
    let (t, l, tl) = filter_ref_8x8(r);
    let mut blk = [[0u8; 8]; 8];
    match mode {
        Intra4x4Mode::Vertical => {
            for row in &mut blk {
                row.copy_from_slice(&t[..8]);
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
                    let s: u16 = t[..8].iter().chain(l.iter()).map(|&v| u16::from(v)).sum();
                    ((s + 8) >> 4) as u8
                }
                (true, false) => {
                    let s: u16 = t[..8].iter().map(|&v| u16::from(v)).sum();
                    ((s + 4) >> 3) as u8
                }
                (false, true) => {
                    let s: u16 = l.iter().map(|&v| u16::from(v)).sum();
                    ((s + 4) >> 3) as u8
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
                    *px = if x == 7 && y == 7 {
                        avg3(t[14], t[15], t[15])
                    } else {
                        avg3(t[i], t[i + 1], t[i + 2])
                    };
                }
            }
        }
        Intra4x4Mode::DiagonalDownRight => {
            let mut p = [0u8; 17];
            for i in 0..8 {
                p[i] = l[7 - i];
            }
            p[8] = tl;
            p[9..17].copy_from_slice(&t[..8]);
            for (y, row) in blk.iter_mut().enumerate() {
                for (x, px) in row.iter_mut().enumerate() {
                    let k = 8 + x - y;
                    *px = avg3(p[k - 1], p[k], p[k + 1]);
                }
            }
        }
        Intra4x4Mode::VerticalRight => {
            let mut p = [0u8; 17];
            for i in 0..8 {
                p[i] = l[7 - i];
            }
            p[8] = tl;
            p[9..17].copy_from_slice(&t[..8]);
            for (y, row) in blk.iter_mut().enumerate() {
                for (x, px) in row.iter_mut().enumerate() {
                    let zvr = 2 * (x as i32) - (y as i32);
                    *px = if zvr >= 0 && (zvr & 1) == 0 {
                        let k = 8 + (x - (y >> 1));
                        avg2(p[k], p[k + 1])
                    } else if zvr > 0 {
                        let k = 8 + (x - (y >> 1));
                        avg3(p[k - 1], p[k], p[k + 1])
                    } else if zvr == -1 {
                        avg3(l[0], tl, t[0])
                    } else {
                        let k = 9 - (y - 2 * x);
                        avg3(p[k + 1], p[k], p[k - 1])
                    };
                }
            }
        }
        Intra4x4Mode::HorizontalDown => {
            let mut p = [0u8; 17];
            for i in 0..8 {
                p[i] = l[7 - i];
            }
            p[8] = tl;
            p[9..17].copy_from_slice(&t[..8]);
            for (y, row) in blk.iter_mut().enumerate() {
                for (x, px) in row.iter_mut().enumerate() {
                    let zhd = 2 * (y as i32) - (x as i32);
                    *px = if zhd >= 0 && (zhd & 1) == 0 {
                        let k = 8 - (y - (x >> 1));
                        avg2(p[k], p[k - 1])
                    } else if zhd > 0 {
                        let k = 8 - (y - (x >> 1));
                        avg3(p[k + 1], p[k], p[k - 1])
                    } else if zhd == -1 {
                        avg3(l[0], tl, t[0])
                    } else {
                        let k = 7 + (x - 2 * y);
                        avg3(p[k - 1], p[k], p[k + 1])
                    };
                }
            }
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
            for (y, row) in blk.iter_mut().enumerate() {
                for (x, px) in row.iter_mut().enumerate() {
                    let zhu = x + 2 * y;
                    let i = y + (x >> 1);
                    *px = if zhu < 13 && (zhu & 1) == 0 {
                        avg2(l[i], l[i + 1])
                    } else if zhu < 13 {
                        avg3(l[i], l[i + 1], l[i + 2])
                    } else if zhu == 13 {
                        avg3(l[6], l[7], l[7])
                    } else {
                        l[7]
                    };
                }
            }
        }
    }
    for (y, row) in blk.iter().enumerate() {
        dst[y * stride..y * stride + 8].copy_from_slice(row);
    }
}
