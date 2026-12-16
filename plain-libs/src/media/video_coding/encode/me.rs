// Adapted from h264r-encoder 0.2.0 for in-process video conversion (see SOURCE.json).
use crate::media::video_coding::avc::frame::FrameBuf;
use crate::media::video_coding::avc::inter::mc_luma;

use crate::media::video_coding::encode::cost::{lambda_motion, sad_block, satd_16x16};
#[derive(Debug, Clone, Copy)]
pub struct MeResult {
    pub mv: [i16; 2],
}
#[inline]
pub(crate) fn mv_cost(mv: [i16; 2], mvp: [i16; 2], lambda: u32) -> u32 {
    let dx = (i32::from(mv[0]) - i32::from(mvp[0])).unsigned_abs();
    let dy = (i32::from(mv[1]) - i32::from(mvp[1])).unsigned_abs();
    let bits_x = if dx == 0 {
        1
    } else {
        2 * (32 - dx.leading_zeros()) + 1
    };
    let bits_y = if dy == 0 {
        1
    } else {
        2 * (32 - dy.leading_zeros()) + 1
    };
    lambda * (bits_x + bits_y)
}
#[must_use]
pub fn search_16x16(
    cur: &FrameBuf,
    ref_pic: &FrameBuf,
    mb_x: usize,
    mb_y: usize,
    mvp: [i16; 2],
    qp: u8,
) -> MeResult {
    let lambda = lambda_motion(qp);
    let px = (mb_x * 16) as i32;
    let py = (mb_y * 16) as i32;
    let src_off = mb_y * 16 * cur.y_stride() + mb_x * 16;
    let src = &cur.y[src_off..];
    let src_stride = cur.y_stride();
    let mut pred_buf = [0u8; 256];
    let eval_sad = |mv: [i16; 2], buf: &mut [u8; 256]| -> u32 {
        mc_luma(
            &ref_pic.y,
            ref_pic.y_stride(),
            ref_pic.coded_width,
            ref_pic.coded_height,
            px * 4 + i32::from(mv[0]),
            py * 4 + i32::from(mv[1]),
            16,
            16,
            buf,
            16,
        );
        sad_block(src, src_stride, buf, 16, 16, 16) + mv_cost(mv, mvp, lambda)
    };
    let mut best_mv = [0i16, 0i16];
    let mut best_cost = eval_sad(best_mv, &mut pred_buf);
    let mvp_int = [(mvp[0] / 4) * 4, (mvp[1] / 4) * 4];
    if mvp_int != best_mv {
        let c = eval_sad(mvp_int, &mut pred_buf);
        if c < best_cost {
            best_cost = c;
            best_mv = mvp_int;
        }
    }
    let (hex_iters, mv_limit) = (8usize, 128i16);
    const HEX: [(i16, i16); 6] = [(-8, 0), (8, 0), (-4, -8), (4, -8), (-4, 8), (4, 8)];
    for _ in 0..hex_iters {
        let center = best_mv;
        let mut improved = false;
        for &(dx, dy) in &HEX {
            let cand = [
                (center[0] + dx).clamp(-mv_limit, mv_limit),
                (center[1] + dy).clamp(-mv_limit, mv_limit),
            ];
            let c = eval_sad(cand, &mut pred_buf);
            if c < best_cost {
                best_cost = c;
                best_mv = cand;
                improved = true;
            }
        }
        if !improved {
            break;
        }
    }
    const DIAMOND: [(i16, i16); 4] = [(-4, 0), (4, 0), (0, -4), (0, 4)];
    let center = best_mv;
    for &(dx, dy) in &DIAMOND {
        let cand = [center[0] + dx, center[1] + dy];
        let c = eval_sad(cand, &mut pred_buf);
        if c < best_cost {
            best_cost = c;
            best_mv = cand;
        }
    }
    let eval_satd = |mv: [i16; 2], buf: &mut [u8; 256]| -> u32 {
        mc_luma(
            &ref_pic.y,
            ref_pic.y_stride(),
            ref_pic.coded_width,
            ref_pic.coded_height,
            px * 4 + i32::from(mv[0]),
            py * 4 + i32::from(mv[1]),
            16,
            16,
            buf,
            16,
        );
        satd_16x16(src, src_stride, buf, 16) + mv_cost(mv, mvp, lambda)
    };
    best_cost = eval_satd(best_mv, &mut pred_buf);
    for step in [2i16, 1i16] {
        let center = best_mv;
        for &(dx, dy) in &[(-step, 0), (step, 0), (0, -step), (0, step)] {
            let cand = [center[0] + dx, center[1] + dy];
            let c = eval_satd(cand, &mut pred_buf);
            if c < best_cost {
                best_cost = c;
                best_mv = cand;
            }
        }
    }
    MeResult { mv: best_mv }
}
