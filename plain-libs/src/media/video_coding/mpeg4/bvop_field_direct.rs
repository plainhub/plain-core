// Adapted from oxideav-mpeg4video 0.1.12 for decoding (see SOURCE.json).
use crate::media::video_coding::mpeg4::interlaced_information::FieldReference;
use crate::media::video_coding::mpeg4::motion::MotionVector;
use crate::media::video_coding::mpeg4::sample::Sample;
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ColocatedFutureField {
    pub mv: MotionVector,
    pub reference_field: FieldReference,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InterlacedDirectMvs {
    pub forward_top: MotionVector,
    pub forward_bottom: MotionVector,
    pub backward_top: MotionVector,
    pub backward_bottom: MotionVector,
}
pub fn delta(
    top_reference_field: FieldReference,
    bottom_reference_field: FieldReference,
    top_field_first: bool,
) -> (i32, i32) {
    use FieldReference::{Bottom, Top};
    match (top_reference_field, bottom_reference_field, top_field_first) {
        (Top, Top, false) => (0, -1),
        (Top, Top, true) => (0, 1),
        (Top, Bottom, false) => (0, 0),
        (Top, Bottom, true) => (0, 0),
        (Bottom, Top, false) => (1, -1),
        (Bottom, Top, true) => (-1, 1),
        (Bottom, Bottom, false) => (1, 0),
        (Bottom, Bottom, true) => (-1, 0),
    }
}
#[inline]
fn field_temporal(trb_frame: i32, trd_frame: i32, delta_i: i32) -> (i32, i32) {
    (2 * trb_frame + delta_i, 2 * trd_frame + delta_i)
}
fn derive_field(
    mv: MotionVector,
    delta_mv: MotionVector,
    trb: i32,
    trd: i32,
) -> (MotionVector, MotionVector) {
    debug_assert!(mv.y % 2 == 0, "co-located field MV.y must be even");
    let mv_y_field = mv.y / 2;
    let mvf_y_field = (trb * mv_y_field) / trd + delta_mv.y;
    let mvf = MotionVector {
        x: (trb * mv.x) / trd + delta_mv.x,
        y: 2 * mvf_y_field,
    };
    let mvb = MotionVector {
        x: if delta_mv.x == 0 {
            ((trb - trd) * mv.x) / trd
        } else {
            mvf.x - mv.x
        },
        y: if delta_mv.y == 0 {
            2 * (((trb - trd) * mv_y_field) / trd)
        } else {
            2 * (mvf_y_field - mv_y_field)
        },
    };
    (mvf, mvb)
}
pub fn interlaced_direct_mvs(
    top: ColocatedFutureField,
    bottom: ColocatedFutureField,
    delta_mv: MotionVector,
    trb_frame: i32,
    trd_frame: i32,
    top_field_first: bool,
) -> InterlacedDirectMvs {
    let (delta_top, delta_bottom) =
        delta(top.reference_field, bottom.reference_field, top_field_first);
    let (trb_top, trd_top) = field_temporal(trb_frame, trd_frame, delta_top);
    let (trb_bot, trd_bot) = field_temporal(trb_frame, trd_frame, delta_bottom);
    let (mvf0, mvb0) = derive_field(top.mv, delta_mv, trb_top, trd_top);
    let (mvf1, mvb1) = derive_field(bottom.mv, delta_mv, trb_bot, trd_bot);
    InterlacedDirectMvs {
        forward_top: mvf0,
        forward_bottom: mvf1,
        backward_top: mvb0,
        backward_bottom: mvb1,
    }
}

pub fn interlaced_direct_prediction<S: Sample>(
    mvs: InterlacedDirectMvs,
    forward_top_ref: FieldReference,
    forward_bottom_ref: FieldReference,
    references: &crate::media::video_coding::mpeg4::bvop_field_motion::BVopFieldReferences<'_, S>,
    mb_x: i32,
    mb_y: i32,
    rounding_type: u8,
    sample_mode: crate::media::video_coding::mpeg4::bvop_field_motion::FieldSampleMode,
) -> crate::media::video_coding::mpeg4::reconstruct::InterPredictionMacroblock {
    use crate::media::video_coding::mpeg4::bvop_field_motion::FieldSampleMode;
    use crate::media::video_coding::mpeg4::field_motion::{
        FieldMotionVectors, field_motion_compensate_one_reference,
        field_motion_compensate_one_reference_qpel,
    };
    use crate::media::video_coding::mpeg4::reconstruct::{
        MACROBLOCK_CHROMA_SIDE, MACROBLOCK_LUMA_SIDE,
    };
    let compensate =
        |luma: &crate::media::video_coding::mpeg4::half_sample::ReferenceVop<'_, S>,
         cb: &crate::media::video_coding::mpeg4::half_sample::ReferenceVop<'_, S>,
         cr: &crate::media::video_coding::mpeg4::half_sample::ReferenceVop<'_, S>,
         mvs: FieldMotionVectors,
         top_ref: bool,
         bottom_ref: bool| match sample_mode {
            FieldSampleMode::HalfSample => field_motion_compensate_one_reference(
                luma,
                cb,
                cr,
                mvs,
                top_ref,
                bottom_ref,
                mb_x,
                mb_y,
                rounding_type,
            ),
            FieldSampleMode::QuarterSample { bits_per_pixel } => {
                field_motion_compensate_one_reference_qpel(
                    luma,
                    cb,
                    cr,
                    mvs,
                    top_ref,
                    bottom_ref,
                    mb_x,
                    mb_y,
                    rounding_type,
                    bits_per_pixel,
                )
            }
        };
    let fwd = compensate(
        references.forward_luma,
        references.forward_cb,
        references.forward_cr,
        FieldMotionVectors {
            top: mvs.forward_top,
            bottom: mvs.forward_bottom,
        },
        forward_top_ref.as_bit(),
        forward_bottom_ref.as_bit(),
    );
    let bak = compensate(
        references.backward_luma,
        references.backward_cb,
        references.backward_cr,
        FieldMotionVectors {
            top: mvs.backward_top,
            bottom: mvs.backward_bottom,
        },
        false,
        true,
    );
    let mut out = crate::media::video_coding::mpeg4::reconstruct::InterPredictionMacroblock::zero();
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
