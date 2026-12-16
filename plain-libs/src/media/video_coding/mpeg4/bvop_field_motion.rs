// Adapted from oxideav-mpeg4video 0.1.12 for decoding (see SOURCE.json).
use crate::media::video_coding::mpeg4::bvop_field_predictor::{FieldMvDirection, FieldPmvBank};
use crate::media::video_coding::mpeg4::field_motion::{
    FieldMotionVectors, field_motion_compensate_one_reference,
    field_motion_compensate_one_reference_qpel,
};
use crate::media::video_coding::mpeg4::half_sample::ReferenceVop;
use crate::media::video_coding::mpeg4::interlaced_information::FieldReference;
use crate::media::video_coding::mpeg4::motion::MotionVector;
use crate::media::video_coding::mpeg4::reconstruct::{
    InterPredictionMacroblock, MACROBLOCK_CHROMA_SIDE, MACROBLOCK_LUMA_SIDE,
};
use crate::media::video_coding::mpeg4::sample::Sample;
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FieldMvDeltas {
    pub top: MotionVector,
    pub bottom: MotionVector,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FieldReferenceFlags {
    pub forward_top: FieldReference,
    pub forward_bottom: FieldReference,
    pub backward_top: FieldReference,
    pub backward_bottom: FieldReference,
}

#[derive(Debug, Clone, Copy)]
pub struct BVopFieldReferences<'a, S: Sample = u8> {
    pub forward_luma: &'a ReferenceVop<'a, S>,
    pub forward_cb: &'a ReferenceVop<'a, S>,
    pub forward_cr: &'a ReferenceVop<'a, S>,
    pub backward_luma: &'a ReferenceVop<'a, S>,
    pub backward_cb: &'a ReferenceVop<'a, S>,
    pub backward_cr: &'a ReferenceVop<'a, S>,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FieldSampleMode {
    HalfSample,
    QuarterSample { bits_per_pixel: u32 },
}
fn average_into(
    fwd: &InterPredictionMacroblock,
    bak: &InterPredictionMacroblock,
) -> InterPredictionMacroblock {
    let mut out = InterPredictionMacroblock::zero();
    for y in 0..MACROBLOCK_LUMA_SIDE {
        for x in 0..MACROBLOCK_LUMA_SIDE {
            out.luma[y][x] = (fwd.luma[y][x] + bak.luma[y][x] + 1) >> 1;
        }
    }
    for y in 0..MACROBLOCK_CHROMA_SIDE {
        for x in 0..MACROBLOCK_CHROMA_SIDE {
            out.cb[y][x] = (fwd.cb[y][x] + bak.cb[y][x] + 1) >> 1;
            out.cr[y][x] = (fwd.cr[y][x] + bak.cr[y][x] + 1) >> 1;
        }
    }
    out
}

fn compensate_one<S: Sample>(
    luma_ref: &ReferenceVop<'_, S>,
    cb_ref: &ReferenceVop<'_, S>,
    cr_ref: &ReferenceVop<'_, S>,
    mvs: FieldMotionVectors,
    top_field_ref: FieldReference,
    bottom_field_ref: FieldReference,
    x: i32,
    y: i32,
    rounding_type: u8,
    sample_mode: FieldSampleMode,
) -> InterPredictionMacroblock {
    match sample_mode {
        FieldSampleMode::HalfSample => field_motion_compensate_one_reference(
            luma_ref,
            cb_ref,
            cr_ref,
            mvs,
            top_field_ref.as_bit(),
            bottom_field_ref.as_bit(),
            x,
            y,
            rounding_type,
        ),
        FieldSampleMode::QuarterSample { bits_per_pixel } => {
            field_motion_compensate_one_reference_qpel(
                luma_ref,
                cb_ref,
                cr_ref,
                mvs,
                top_field_ref.as_bit(),
                bottom_field_ref.as_bit(),
                x,
                y,
                rounding_type,
                bits_per_pixel,
            )
        }
    }
}

pub fn field_forward_prediction<S: Sample>(
    bank: &mut FieldPmvBank,
    deltas: FieldMvDeltas,
    references: &BVopFieldReferences<'_, S>,
    refs: FieldReferenceFlags,
    mb_x: i32,
    mb_y: i32,
    rounding_type: u8,
    sample_mode: FieldSampleMode,
) -> InterPredictionMacroblock {
    let FieldMvDirection { top, bottom } = bank.field_forward(deltas.top, deltas.bottom);
    compensate_one(
        references.forward_luma,
        references.forward_cb,
        references.forward_cr,
        FieldMotionVectors { top, bottom },
        refs.forward_top,
        refs.forward_bottom,
        mb_x,
        mb_y,
        rounding_type,
        sample_mode,
    )
}

pub fn field_backward_prediction<S: Sample>(
    bank: &mut FieldPmvBank,
    deltas: FieldMvDeltas,
    references: &BVopFieldReferences<'_, S>,
    refs: FieldReferenceFlags,
    mb_x: i32,
    mb_y: i32,
    rounding_type: u8,
    sample_mode: FieldSampleMode,
) -> InterPredictionMacroblock {
    let FieldMvDirection { top, bottom } = bank.field_backward(deltas.top, deltas.bottom);
    compensate_one(
        references.backward_luma,
        references.backward_cb,
        references.backward_cr,
        FieldMotionVectors { top, bottom },
        refs.backward_top,
        refs.backward_bottom,
        mb_x,
        mb_y,
        rounding_type,
        sample_mode,
    )
}

pub fn field_bidirectional_prediction<S: Sample>(
    bank: &mut FieldPmvBank,
    mvd: [MotionVector; 4],
    references: &BVopFieldReferences<'_, S>,
    refs: FieldReferenceFlags,
    mb_x: i32,
    mb_y: i32,
    rounding_type: u8,
    sample_mode: FieldSampleMode,
) -> InterPredictionMacroblock {
    let (forward, backward) = bank.field_bidirectional(mvd);
    let fwd = compensate_one(
        references.forward_luma,
        references.forward_cb,
        references.forward_cr,
        FieldMotionVectors {
            top: forward.top,
            bottom: forward.bottom,
        },
        refs.forward_top,
        refs.forward_bottom,
        mb_x,
        mb_y,
        rounding_type,
        sample_mode,
    );
    let bak = compensate_one(
        references.backward_luma,
        references.backward_cb,
        references.backward_cr,
        FieldMotionVectors {
            top: backward.top,
            bottom: backward.bottom,
        },
        refs.backward_top,
        refs.backward_bottom,
        mb_x,
        mb_y,
        rounding_type,
        sample_mode,
    );
    average_into(&fwd, &bak)
}
