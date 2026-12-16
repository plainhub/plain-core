// Adapted from oxideav-mpeg4video 0.1.12 for decoding (see SOURCE.json).
use crate::media::video_coding::mpeg4::half_sample::ReferenceVop;
use crate::media::video_coding::mpeg4::motion::{FieldMvPair, MotionVector};
use crate::media::video_coding::mpeg4::quarter_sample::interpolate_block_qpel_field_into_any;
use crate::media::video_coding::mpeg4::reconstruct::{
    InterPredictionMacroblock, MACROBLOCK_CHROMA_SIDE, MACROBLOCK_LUMA_SIDE,
};
use crate::media::video_coding::mpeg4::sample::Sample;
#[inline]
pub const fn div2_round(x: i32) -> i32 {
    (x >> 1) | (x & 1)
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FieldMotionVectors {
    pub top: MotionVector,
    pub bottom: MotionVector,
}
pub fn reconstruct_field_motion_vectors_wrapped(
    pair: FieldMvPair,
    px: i32,
    py: i32,
    vop_fcode: u8,
) -> FieldMotionVectors {
    let f = 1i32 << (vop_fcode.clamp(1, 7) - 1);
    let (low, high, range) = (-32 * f, 32 * f - 1, 64 * f);
    let wrap = |mut v: i32| {
        if v < low {
            v += range;
        }
        if v > high {
            v -= range;
        }
        v
    };
    let py_half = py / 2;
    let top = MotionVector {
        x: wrap(pair.top.dx + px),
        y: 2 * wrap(pair.top.dy + py_half),
    };
    let bottom = MotionVector {
        x: wrap(pair.bottom.dx + px),
        y: 2 * wrap(pair.bottom.dy + py_half),
    };
    FieldMotionVectors { top, bottom }
}

pub fn mc<S: Sample>(
    pred: &mut [S],
    pred_stride: usize,
    reference: &ReferenceVop<'_, S>,
    x: i32,
    y: i32,
    width: usize,
    height: usize,
    dx_halfpel: i32,
    dy_halfpel: i32,
    rounding: u8,
    pred_y0: usize,
    ref_y0: i32,
    y_incr: i32,
) {
    let rc = (rounding & 1) as i32;
    let dx = dx_halfpel >> 1;
    let dy = y_incr * (dy_halfpel >> y_incr);
    let half_x = (dx_halfpel & 1) != 0;
    let half_y = (dy_halfpel & y_incr) != 0;
    let y_incr_u = y_incr as usize;
    let fetch = |xr: i32, yr: i32| -> i32 { reference.fetch_clamped(xr, yr).working() };
    let need_w = width + usize::from(half_x);
    let (x0, y_first) = (x + dx, y + dy + ref_y0);
    let rows = height.div_ceil(y_incr_u);
    let y_last = y_first + (rows as i32 - 1) * y_incr + if half_y { y_incr } else { 0 };
    if width > 0
        && rows > 0
        && reference.row_run(x0, y_first, need_w).is_some()
        && reference.row_run(x0, y_last, need_w).is_some()
    {
        let rc32 = rc as u32;
        for r in 0..rows {
            let y_ref = y_first + r as i32 * y_incr;
            let top = reference
                .row_run(x0, y_ref, need_w)
                .expect("row inside the plane");
            let dst_row = r * y_incr_u + pred_y0;
            let dst = &mut pred[dst_row * pred_stride..dst_row * pred_stride + width];
            match (half_y, half_x) {
                (false, false) => dst.copy_from_slice(&top[..width]),
                (false, true) => {
                    for ((d, &a), &b) in dst.iter_mut().zip(top).zip(&top[1..]) {
                        *d = S::average2(a, b, rc32);
                    }
                }
                (true, false) => {
                    let bot = reference
                        .row_run(x0, y_ref + y_incr, need_w)
                        .expect("row inside the plane");
                    for ((d, &a), &c) in dst.iter_mut().zip(top).zip(bot) {
                        *d = S::average2(a, c, rc32);
                    }
                }
                (true, true) => {
                    let bot = reference
                        .row_run(x0, y_ref + y_incr, need_w)
                        .expect("row inside the plane");
                    for (i, d) in dst.iter_mut().enumerate() {
                        *d = S::average4(top[i], top[i + 1], bot[i], bot[i + 1], rc32);
                    }
                }
            }
        }
        return;
    }
    let mut iy: usize = 0;
    while iy < height {
        for ix in 0..width {
            let x_ref = x + dx + ix as i32;
            let y_ref = y + dy + iy as i32 + ref_y0;
            let value: i32 = match (half_y, half_x) {
                (true, true) => {
                    (fetch(x_ref, y_ref)
                        + fetch(x_ref + 1, y_ref)
                        + fetch(x_ref, y_ref + y_incr)
                        + fetch(x_ref + 1, y_ref + y_incr)
                        + 2
                        - rc)
                        >> 2
                }
                (true, false) => (fetch(x_ref, y_ref) + fetch(x_ref, y_ref + y_incr) + 1 - rc) >> 1,
                (false, true) => (fetch(x_ref, y_ref) + fetch(x_ref + 1, y_ref) + 1 - rc) >> 1,
                (false, false) => fetch(x_ref, y_ref),
            };
            let dst_row = iy + pred_y0;
            pred[dst_row * pred_stride + ix] = S::narrow(value);
        }
        iy += y_incr_u;
    }
}

pub fn field_motion_compensate_one_reference<S: Sample>(
    luma_ref: &ReferenceVop<'_, S>,
    cb_ref: &ReferenceVop<'_, S>,
    cr_ref: &ReferenceVop<'_, S>,
    mvs: FieldMotionVectors,
    top_field_ref: bool,
    bottom_field_ref: bool,
    x: i32,
    y: i32,
    rounding_type: u8,
) -> InterPredictionMacroblock {
    let top_ref_y0 = top_field_ref as i32;
    let bot_ref_y0 = bottom_field_ref as i32;
    let mut luma = [S::ZERO; MACROBLOCK_LUMA_SIDE * MACROBLOCK_LUMA_SIDE];
    let mut cb = [S::ZERO; MACROBLOCK_CHROMA_SIDE * MACROBLOCK_CHROMA_SIDE];
    let mut cr = [S::ZERO; MACROBLOCK_CHROMA_SIDE * MACROBLOCK_CHROMA_SIDE];
    mc(
        &mut luma,
        MACROBLOCK_LUMA_SIDE,
        luma_ref,
        x,
        y,
        MACROBLOCK_LUMA_SIDE,
        MACROBLOCK_LUMA_SIDE,
        mvs.top.x,
        mvs.top.y,
        rounding_type,
        0,
        top_ref_y0,
        2,
    );
    mc(
        &mut luma,
        MACROBLOCK_LUMA_SIDE,
        luma_ref,
        x,
        y,
        MACROBLOCK_LUMA_SIDE,
        MACROBLOCK_LUMA_SIDE,
        mvs.bottom.x,
        mvs.bottom.y,
        rounding_type,
        1,
        bot_ref_y0,
        2,
    );
    let cx = x / 2;
    let cy = y / 2;
    let top_cx = div2_round(mvs.top.x);
    let top_cy = field_chroma_dy(mvs.top.y);
    let bot_cx = div2_round(mvs.bottom.x);
    let bot_cy = field_chroma_dy(mvs.bottom.y);
    for (plane, reference) in [(&mut cb, cb_ref), (&mut cr, cr_ref)] {
        mc(
            plane,
            MACROBLOCK_CHROMA_SIDE,
            reference,
            cx,
            cy,
            MACROBLOCK_CHROMA_SIDE,
            MACROBLOCK_CHROMA_SIDE,
            top_cx,
            top_cy,
            rounding_type,
            0,
            top_ref_y0,
            2,
        );
        mc(
            plane,
            MACROBLOCK_CHROMA_SIDE,
            reference,
            cx,
            cy,
            MACROBLOCK_CHROMA_SIDE,
            MACROBLOCK_CHROMA_SIDE,
            bot_cx,
            bot_cy,
            rounding_type,
            1,
            bot_ref_y0,
            2,
        );
    }
    let mut out = InterPredictionMacroblock::zero();
    for row in 0..MACROBLOCK_LUMA_SIDE {
        for col in 0..MACROBLOCK_LUMA_SIDE {
            out.luma[row][col] = luma[row * MACROBLOCK_LUMA_SIDE + col].working();
        }
    }
    for row in 0..MACROBLOCK_CHROMA_SIDE {
        for col in 0..MACROBLOCK_CHROMA_SIDE {
            out.cb[row][col] = cb[row * MACROBLOCK_CHROMA_SIDE + col].working();
            out.cr[row][col] = cr[row * MACROBLOCK_CHROMA_SIDE + col].working();
        }
    }
    out
}
#[inline]
pub const fn field_chroma_dy(luma_field_mvy: i32) -> i32 {
    2 * div2_round(luma_field_mvy / 2)
}
#[inline]
pub const fn half_pel_chroma_mv_from_qpel(qpel_component: i32) -> i32 {
    qpel_component / 2
}
#[inline]
pub const fn field_chroma_dy_qpel(luma_field_mvy_qpel: i32) -> i32 {
    2 * div2_round(luma_field_mvy_qpel >> 2)
}

pub fn field_motion_compensate_one_reference_qpel<S: Sample>(
    luma_ref: &ReferenceVop<'_, S>,
    cb_ref: &ReferenceVop<'_, S>,
    cr_ref: &ReferenceVop<'_, S>,
    mvs: FieldMotionVectors,
    top_field_ref: bool,
    bottom_field_ref: bool,
    x: i32,
    y: i32,
    rounding_type: u8,
    bits_per_pixel: u32,
) -> InterPredictionMacroblock {
    let top_ref_y0 = top_field_ref as i32;
    let bot_ref_y0 = bottom_field_ref as i32;
    let half_h = MACROBLOCK_LUMA_SIDE / 2;
    let sub_w = MACROBLOCK_LUMA_SIDE / 2;
    let mut top_field = [S::ZERO; MACROBLOCK_LUMA_SIDE * (MACROBLOCK_LUMA_SIDE / 2)];
    let mut bot_field = [S::ZERO; MACROBLOCK_LUMA_SIDE * (MACROBLOCK_LUMA_SIDE / 2)];
    for (field_buf, mv, ref_y0) in [
        (&mut top_field, mvs.top, top_ref_y0),
        (&mut bot_field, mvs.bottom, bot_ref_y0),
    ] {
        for sub in 0..2 {
            let x_off = sub * sub_w;
            let mut sub_buf = [S::ZERO; (MACROBLOCK_LUMA_SIDE / 2) * (MACROBLOCK_LUMA_SIDE / 2)];
            interpolate_block_qpel_field_into_any(
                luma_ref,
                mv.x,
                mv.y,
                x + x_off as i32,
                y,
                sub_w,
                half_h,
                ref_y0,
                rounding_type,
                bits_per_pixel,
                &mut sub_buf,
            );
            for (line, sub_line) in sub_buf.chunks_exact(sub_w).enumerate() {
                let dst = line * MACROBLOCK_LUMA_SIDE + x_off;
                field_buf[dst..dst + sub_w].copy_from_slice(sub_line);
            }
        }
    }
    let top_cx = div2_round(half_pel_chroma_mv_from_qpel(mvs.top.x));
    let top_cy = field_chroma_dy_qpel(mvs.top.y);
    let bot_cx = div2_round(half_pel_chroma_mv_from_qpel(mvs.bottom.x));
    let bot_cy = field_chroma_dy_qpel(mvs.bottom.y);
    let cx = x / 2;
    let cy = y / 2;
    let mut cb = [S::ZERO; MACROBLOCK_CHROMA_SIDE * MACROBLOCK_CHROMA_SIDE];
    let mut cr = [S::ZERO; MACROBLOCK_CHROMA_SIDE * MACROBLOCK_CHROMA_SIDE];
    for (plane, reference) in [(&mut cb, cb_ref), (&mut cr, cr_ref)] {
        mc(
            plane,
            MACROBLOCK_CHROMA_SIDE,
            reference,
            cx,
            cy,
            MACROBLOCK_CHROMA_SIDE,
            MACROBLOCK_CHROMA_SIDE,
            top_cx,
            top_cy,
            rounding_type,
            0,
            top_ref_y0,
            2,
        );
        mc(
            plane,
            MACROBLOCK_CHROMA_SIDE,
            reference,
            cx,
            cy,
            MACROBLOCK_CHROMA_SIDE,
            MACROBLOCK_CHROMA_SIDE,
            bot_cx,
            bot_cy,
            rounding_type,
            1,
            bot_ref_y0,
            2,
        );
    }
    let mut out = InterPredictionMacroblock::zero();
    for r in 0..half_h {
        for col in 0..MACROBLOCK_LUMA_SIDE {
            out.luma[2 * r][col] = top_field[r * MACROBLOCK_LUMA_SIDE + col].working();
            out.luma[2 * r + 1][col] = bot_field[r * MACROBLOCK_LUMA_SIDE + col].working();
        }
    }
    for row in 0..MACROBLOCK_CHROMA_SIDE {
        for col in 0..MACROBLOCK_CHROMA_SIDE {
            out.cb[row][col] = cb[row * MACROBLOCK_CHROMA_SIDE + col].working();
            out.cr[row][col] = cr[row * MACROBLOCK_CHROMA_SIDE + col].working();
        }
    }
    out
}
