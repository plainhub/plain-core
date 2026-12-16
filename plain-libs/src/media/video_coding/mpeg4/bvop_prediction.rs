// Adapted from oxideav-mpeg4video 0.1.12 for decoding (see SOURCE.json).
use crate::media::video_coding::mpeg4::half_sample::{ReferenceVop, interpolate_block_into};
use crate::media::video_coding::mpeg4::motion::MotionVector;
use crate::media::video_coding::mpeg4::quarter_sample::interpolate_block_qpel_into_any;
pub const SUB_BLOCK_SIDE: usize = 8;
pub const MB_SUB_BLOCKS: usize = 4;
pub const MB_LUMA_SIDE: usize = 16;
pub const MB_LUMA_PIXELS: usize = MB_LUMA_SIDE * MB_LUMA_SIDE;
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BVopSampleMode {
    HalfPel,
    QuarterPel { bits_per_pixel: u32 },
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BVopPredictionMode {
    ForwardOnly,
    BackwardOnly,
    Bidirectional,
    Direct,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BVopMvPair {
    pub forward: MotionVector,
    pub backward: MotionVector,
}
pub fn average_bidirectional_into(a: &[u8], b: &[u8], out: &mut [u8]) {
    assert!(
        a.len() == b.len(),
        "average_bidirectional_into: a.len() ({}) != b.len() ({})",
        a.len(),
        b.len(),
    );
    assert!(
        out.len() >= a.len(),
        "average_bidirectional_into: out.len() ({}) < a.len() ({})",
        out.len(),
        a.len(),
    );
    for (k, slot) in out.iter_mut().enumerate().take(a.len()) {
        *slot = super::sample::average2(a[k], b[k], 0);
    }
}

fn interpolate_luma(
    side: usize,
    reference: &ReferenceVop<'_>,
    mv: MotionVector,
    origin_x: i32,
    origin_y: i32,
    mode: BVopSampleMode,
    vop_rounding_type: u8,
    out: &mut [u8],
) {
    match mode {
        BVopSampleMode::HalfPel => {
            interpolate_block_into(
                reference,
                mv.x,
                mv.y,
                origin_x,
                origin_y,
                side,
                side,
                vop_rounding_type,
                out,
            );
        }
        BVopSampleMode::QuarterPel { bits_per_pixel } => {
            interpolate_block_qpel_into_any(
                reference,
                mv.x,
                mv.y,
                origin_x,
                origin_y,
                side,
                side,
                vop_rounding_type,
                bits_per_pixel,
                out,
            );
        }
    }
}
pub const SUB_BLOCK_OFFSETS: [(i32, i32); MB_SUB_BLOCKS] = [
    (0, 0),                                         // i = 0 — top-left
    (SUB_BLOCK_SIDE as i32, 0),                     // i = 1 — top-right
    (0, SUB_BLOCK_SIDE as i32),                     // i = 2 — bottom-left
    (SUB_BLOCK_SIDE as i32, SUB_BLOCK_SIDE as i32), // i = 3 — bottom-right
];
fn place_sub_block(sub: &[u8], sub_block_index: usize, mb_buf: &mut [u8]) {
    let (dx, dy) = SUB_BLOCK_OFFSETS[sub_block_index];
    let dx = dx as usize;
    let dy = dy as usize;
    for j in 0..SUB_BLOCK_SIDE {
        let src_row = &sub[j * SUB_BLOCK_SIDE..(j + 1) * SUB_BLOCK_SIDE];
        let dst_row_start = (dy + j) * MB_LUMA_SIDE + dx;
        mb_buf[dst_row_start..dst_row_start + SUB_BLOCK_SIDE].copy_from_slice(src_row);
    }
}

pub fn generate_b_vop_luma_prediction_into(
    forward_ref: &ReferenceVop<'_>,
    backward_ref: &ReferenceVop<'_>,
    mvs: &[BVopMvPair; MB_SUB_BLOCKS],
    mb_origin_x: i32,
    mb_origin_y: i32,
    vop_rounding_type: u8,
    mode: BVopSampleMode,
    prediction_mode: BVopPredictionMode,
    out: &mut [u8],
) {
    assert!(
        out.len() >= MB_LUMA_PIXELS,
        "generate_b_vop_luma_prediction_into: out.len() ({}) < {}",
        out.len(),
        MB_LUMA_PIXELS,
    );
    match prediction_mode {
        BVopPredictionMode::ForwardOnly => {
            interpolate_luma(
                MB_LUMA_SIDE,
                forward_ref,
                mvs[0].forward,
                mb_origin_x,
                mb_origin_y,
                mode,
                vop_rounding_type,
                &mut out[..MB_LUMA_PIXELS],
            );
        }
        BVopPredictionMode::BackwardOnly => {
            interpolate_luma(
                MB_LUMA_SIDE,
                backward_ref,
                mvs[0].backward,
                mb_origin_x,
                mb_origin_y,
                mode,
                vop_rounding_type,
                &mut out[..MB_LUMA_PIXELS],
            );
        }
        BVopPredictionMode::Bidirectional => {
            let mut buf_f = [0u8; MB_LUMA_PIXELS];
            let mut buf_b = [0u8; MB_LUMA_PIXELS];
            interpolate_luma(
                MB_LUMA_SIDE,
                forward_ref,
                mvs[0].forward,
                mb_origin_x,
                mb_origin_y,
                mode,
                vop_rounding_type,
                &mut buf_f,
            );
            interpolate_luma(
                MB_LUMA_SIDE,
                backward_ref,
                mvs[0].backward,
                mb_origin_x,
                mb_origin_y,
                mode,
                vop_rounding_type,
                &mut buf_b,
            );
            average_bidirectional_into(&buf_f, &buf_b, &mut out[..MB_LUMA_PIXELS]);
        }
        BVopPredictionMode::Direct => {
            let mut sub_buf_f = [0u8; SUB_BLOCK_SIDE * SUB_BLOCK_SIDE];
            let mut sub_buf_b = [0u8; SUB_BLOCK_SIDE * SUB_BLOCK_SIDE];
            let mut sub_buf_avg = [0u8; SUB_BLOCK_SIDE * SUB_BLOCK_SIDE];
            for (i, &(dx, dy)) in SUB_BLOCK_OFFSETS.iter().enumerate() {
                let origin_x = mb_origin_x + dx;
                let origin_y = mb_origin_y + dy;
                let pair = mvs[i];
                interpolate_luma(
                    SUB_BLOCK_SIDE,
                    forward_ref,
                    pair.forward,
                    origin_x,
                    origin_y,
                    mode,
                    vop_rounding_type,
                    &mut sub_buf_f,
                );
                interpolate_luma(
                    SUB_BLOCK_SIDE,
                    backward_ref,
                    pair.backward,
                    origin_x,
                    origin_y,
                    mode,
                    vop_rounding_type,
                    &mut sub_buf_b,
                );
                average_bidirectional_into(&sub_buf_f, &sub_buf_b, &mut sub_buf_avg);
                place_sub_block(&sub_buf_avg, i, out);
            }
        }
    }
}

pub fn generate_b_vop_luma_prediction(
    forward_ref: &ReferenceVop<'_>,
    backward_ref: &ReferenceVop<'_>,
    mvs: &[BVopMvPair; MB_SUB_BLOCKS],
    mb_origin_x: i32,
    mb_origin_y: i32,
    vop_rounding_type: u8,
    mode: BVopSampleMode,
    prediction_mode: BVopPredictionMode,
) -> Vec<u8> {
    let mut out = vec![0u8; MB_LUMA_PIXELS];
    generate_b_vop_luma_prediction_into(
        forward_ref,
        backward_ref,
        mvs,
        mb_origin_x,
        mb_origin_y,
        vop_rounding_type,
        mode,
        prediction_mode,
        &mut out,
    );
    out
}
pub const CHROMA_BLOCK_SIDE: usize = 8;
pub const CHROMA_BLOCK_PIXELS: usize = CHROMA_BLOCK_SIDE * CHROMA_BLOCK_SIDE;

pub fn generate_b_vop_chroma_prediction_into(
    forward_chroma_ref: &ReferenceVop<'_>,
    backward_chroma_ref: &ReferenceVop<'_>,
    forward_chroma_mv: MotionVector,
    backward_chroma_mv: MotionVector,
    chroma_mb_origin_x: i32,
    chroma_mb_origin_y: i32,
    vop_rounding_type: u8,
    prediction_mode: BVopPredictionMode,
    out: &mut [u8],
) {
    assert!(
        out.len() >= CHROMA_BLOCK_PIXELS,
        "generate_b_vop_chroma_prediction_into: out.len() ({}) < {}",
        out.len(),
        CHROMA_BLOCK_PIXELS,
    );
    let mut buf_f = [0u8; CHROMA_BLOCK_PIXELS];
    let mut buf_b = [0u8; CHROMA_BLOCK_PIXELS];
    match prediction_mode {
        BVopPredictionMode::ForwardOnly => {
            interpolate_block_into(
                forward_chroma_ref,
                forward_chroma_mv.x,
                forward_chroma_mv.y,
                chroma_mb_origin_x,
                chroma_mb_origin_y,
                CHROMA_BLOCK_SIDE,
                CHROMA_BLOCK_SIDE,
                vop_rounding_type,
                &mut out[..CHROMA_BLOCK_PIXELS],
            );
        }
        BVopPredictionMode::BackwardOnly => {
            interpolate_block_into(
                backward_chroma_ref,
                backward_chroma_mv.x,
                backward_chroma_mv.y,
                chroma_mb_origin_x,
                chroma_mb_origin_y,
                CHROMA_BLOCK_SIDE,
                CHROMA_BLOCK_SIDE,
                vop_rounding_type,
                &mut out[..CHROMA_BLOCK_PIXELS],
            );
        }
        BVopPredictionMode::Bidirectional | BVopPredictionMode::Direct => {
            interpolate_block_into(
                forward_chroma_ref,
                forward_chroma_mv.x,
                forward_chroma_mv.y,
                chroma_mb_origin_x,
                chroma_mb_origin_y,
                CHROMA_BLOCK_SIDE,
                CHROMA_BLOCK_SIDE,
                vop_rounding_type,
                &mut buf_f,
            );
            interpolate_block_into(
                backward_chroma_ref,
                backward_chroma_mv.x,
                backward_chroma_mv.y,
                chroma_mb_origin_x,
                chroma_mb_origin_y,
                CHROMA_BLOCK_SIDE,
                CHROMA_BLOCK_SIDE,
                vop_rounding_type,
                &mut buf_b,
            );
            average_bidirectional_into(&buf_f, &buf_b, &mut out[..CHROMA_BLOCK_PIXELS]);
        }
    }
}

pub fn generate_b_vop_chroma_prediction(
    forward_chroma_ref: &ReferenceVop<'_>,
    backward_chroma_ref: &ReferenceVop<'_>,
    forward_chroma_mv: MotionVector,
    backward_chroma_mv: MotionVector,
    chroma_mb_origin_x: i32,
    chroma_mb_origin_y: i32,
    vop_rounding_type: u8,
    prediction_mode: BVopPredictionMode,
) -> Vec<u8> {
    let mut out = vec![0u8; CHROMA_BLOCK_PIXELS];
    generate_b_vop_chroma_prediction_into(
        forward_chroma_ref,
        backward_chroma_ref,
        forward_chroma_mv,
        backward_chroma_mv,
        chroma_mb_origin_x,
        chroma_mb_origin_y,
        vop_rounding_type,
        prediction_mode,
        &mut out,
    );
    out
}

pub fn predict_b_vop_macroblock(
    forward_ref: &ReferenceVop<'_>,
    backward_ref: &ReferenceVop<'_>,
    forward_cb_ref: &ReferenceVop<'_>,
    backward_cb_ref: &ReferenceVop<'_>,
    forward_cr_ref: &ReferenceVop<'_>,
    backward_cr_ref: &ReferenceVop<'_>,
    mvs: &[BVopMvPair; MB_SUB_BLOCKS],
    forward_chroma_mv: MotionVector,
    backward_chroma_mv: MotionVector,
    mb_origin_x: i32,
    mb_origin_y: i32,
    vop_rounding_type: u8,
    mode: BVopSampleMode,
    prediction_mode: BVopPredictionMode,
) -> crate::media::video_coding::mpeg4::reconstruct::InterPredictionMacroblock {
    use crate::media::video_coding::mpeg4::reconstruct::{
        InterPredictionMacroblock, MACROBLOCK_CHROMA_SIDE, MACROBLOCK_LUMA_SIDE,
    };
    let luma_flat = generate_b_vop_luma_prediction(
        forward_ref,
        backward_ref,
        mvs,
        mb_origin_x,
        mb_origin_y,
        vop_rounding_type,
        mode,
        prediction_mode,
    );
    let cmb_x = mb_origin_x / 2;
    let cmb_y = mb_origin_y / 2;
    let cb_flat = generate_b_vop_chroma_prediction(
        forward_cb_ref,
        backward_cb_ref,
        forward_chroma_mv,
        backward_chroma_mv,
        cmb_x,
        cmb_y,
        vop_rounding_type,
        prediction_mode,
    );
    let cr_flat = generate_b_vop_chroma_prediction(
        forward_cr_ref,
        backward_cr_ref,
        forward_chroma_mv,
        backward_chroma_mv,
        cmb_x,
        cmb_y,
        vop_rounding_type,
        prediction_mode,
    );
    let mut out = InterPredictionMacroblock::zero();
    for y in 0..MACROBLOCK_LUMA_SIDE {
        for x in 0..MACROBLOCK_LUMA_SIDE {
            out.luma[y][x] = i32::from(luma_flat[y * MACROBLOCK_LUMA_SIDE + x]);
        }
    }
    for y in 0..MACROBLOCK_CHROMA_SIDE {
        for x in 0..MACROBLOCK_CHROMA_SIDE {
            out.cb[y][x] = i32::from(cb_flat[y * MACROBLOCK_CHROMA_SIDE + x]);
            out.cr[y][x] = i32::from(cr_flat[y * MACROBLOCK_CHROMA_SIDE + x]);
        }
    }
    out
}

pub fn reconstruct_b_vop_macroblock(
    forward_ref: &ReferenceVop<'_>,
    backward_ref: &ReferenceVop<'_>,
    forward_cb_ref: &ReferenceVop<'_>,
    backward_cb_ref: &ReferenceVop<'_>,
    forward_cr_ref: &ReferenceVop<'_>,
    backward_cr_ref: &ReferenceVop<'_>,
    mvs: &[BVopMvPair; MB_SUB_BLOCKS],
    forward_chroma_mv: MotionVector,
    backward_chroma_mv: MotionVector,
    residual: &crate::media::video_coding::mpeg4::block::InterMacroblock,
    mb_origin_x: i32,
    mb_origin_y: i32,
    vop_rounding_type: u8,
    mode: BVopSampleMode,
    prediction_mode: BVopPredictionMode,
    bits_per_pixel: u32,
) -> crate::media::video_coding::mpeg4::reconstruct::ReconstructedMacroblock {
    let prediction = predict_b_vop_macroblock(
        forward_ref,
        backward_ref,
        forward_cb_ref,
        backward_cb_ref,
        forward_cr_ref,
        backward_cr_ref,
        mvs,
        forward_chroma_mv,
        backward_chroma_mv,
        mb_origin_x,
        mb_origin_y,
        vop_rounding_type,
        mode,
        prediction_mode,
    );
    crate::media::video_coding::mpeg4::reconstruct::reconstruct_inter_macroblock(
        &prediction,
        residual,
        bits_per_pixel,
    )
}
