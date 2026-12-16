// Adapted from oxideav-mpeg4video 0.1.12 for decoding (see SOURCE.json).
use crate::media::video_coding::mpeg4::bitreader::BitReader;
use crate::media::video_coding::mpeg4::macroblock::DerivedMbType;
use crate::media::video_coding::mpeg4::motion::{
    MotionParseError, MotionVector, MvMode, decode_motion_vector_delta, predict_motion_vector,
    reconstruct_motion_vector,
};
use crate::media::video_coding::mpeg4::mv_predictor_grid::{
    LUMA_BLOCKS_PER_MB, MbMv, MbMvRecord, MvGrid, MvGridError,
};
use crate::media::video_coding::mpeg4::sample::Sample;
#[derive(Debug, Clone, Copy, PartialEq, Eq)]

pub enum PvopMbMotion {
    Skipped,
    Intra,
    OneMv(MotionVector),
    FourMv([MotionVector; 4]),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum PvopMvError {
    Motion(MotionParseError),
    Grid(MvGridError),
}
impl core::fmt::Display for PvopMvError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            PvopMvError::Motion(e) => write!(f, "p-vop motion-vector decode failed: {e}"),
            PvopMvError::Grid(e) => write!(f, "p-vop mv-grid access failed: {e}"),
        }
    }
}
impl std::error::Error for PvopMvError {}
impl From<MotionParseError> for PvopMvError {
    fn from(e: MotionParseError) -> Self {
        PvopMvError::Motion(e)
    }
}
impl From<MvGridError> for PvopMvError {
    fn from(e: MvGridError) -> Self {
        PvopMvError::Grid(e)
    }
}
#[derive(Debug, Clone)]

pub struct MvDriver {
    grid: MvGrid,
    vop_fcode_forward: u8,
}
impl MvDriver {
    pub fn new(mb_rows: usize, mb_cols: usize, vop_fcode_forward: u8) -> Self {
        Self {
            grid: MvGrid::new(mb_rows, mb_cols),
            vop_fcode_forward,
        }
    }
    pub fn decode_macroblock(
        &mut self,
        br: &mut BitReader<'_>,
        mb_row: usize,
        mb_col: usize,
        not_coded: bool,
        mb_type: Option<DerivedMbType>,
    ) -> Result<PvopMbMotion, PvopMvError> {
        if not_coded {
            self.grid
                .record_one_mv(mb_row, mb_col, MotionVector { x: 0, y: 0 })?;
            return Ok(PvopMbMotion::Skipped);
        }
        match mb_type {
            Some(DerivedMbType::Intra) | Some(DerivedMbType::IntraQ) | None => {
                self.grid
                    .record_one_mv(mb_row, mb_col, MotionVector { x: 0, y: 0 })?;
                Ok(PvopMbMotion::Intra)
            }
            Some(DerivedMbType::Inter) | Some(DerivedMbType::InterQ) => {
                let mv = self.decode_one_mv(br, mb_row, mb_col)?;
                Ok(PvopMbMotion::OneMv(mv))
            }
            Some(DerivedMbType::Inter4V) => {
                let mvs = self.decode_four_mv(br, mb_row, mb_col)?;
                Ok(PvopMbMotion::FourMv(mvs))
            }
        }
    }
    pub fn decode_field_macroblock(
        &mut self,
        br: &mut BitReader<'_>,
        mb_row: usize,
        mb_col: usize,
    ) -> Result<crate::media::video_coding::mpeg4::field_motion::FieldMotionVectors, PvopMvError>
    {
        let candidates = self.grid.field_predictor_candidates(mb_row, mb_col)?;
        let predictor =
            crate::media::video_coding::mpeg4::motion::predict_field_motion_vector(candidates);
        let pair = crate::media::video_coding::mpeg4::motion::decode_field_motion_vector_pair(
            br,
            MvMode::Forward,
            self.vop_fcode_forward,
        )?;
        let mvs = crate::media::video_coding::mpeg4::field_motion::reconstruct_field_motion_vectors_wrapped(
            pair,
            predictor.x,
            predictor.y,
            self.vop_fcode_forward,
        );
        self.grid
            .record_field(mb_row, mb_col, mvs.top, mvs.bottom)?;
        Ok(mvs)
    }
    pub fn record_gmc_macroblock(
        &mut self,
        mb_row: usize,
        mb_col: usize,
        averaged_mv: MotionVector,
    ) -> Result<(), PvopMvError> {
        self.grid.record_one_mv(mb_row, mb_col, averaged_mv)?;
        Ok(())
    }
    fn decode_one_mv(
        &mut self,
        br: &mut BitReader<'_>,
        mb_row: usize,
        mb_col: usize,
    ) -> Result<MotionVector, PvopMvError> {
        let candidates = self.grid.predictor_candidates(mb_row, mb_col, 0)?;
        let predictor = predict_motion_vector(candidates);
        let delta = decode_motion_vector_delta(br, MvMode::Forward, self.vop_fcode_forward)?;
        let mv =
            reconstruct_motion_vector(delta, predictor.x, predictor.y, self.vop_fcode_forward)?;
        self.grid.record_one_mv(mb_row, mb_col, mv)?;
        Ok(mv)
    }
    fn decode_four_mv(
        &mut self,
        br: &mut BitReader<'_>,
        mb_row: usize,
        mb_col: usize,
    ) -> Result<[MotionVector; 4], PvopMvError> {
        let mut mvs = [MotionVector { x: 0, y: 0 }; LUMA_BLOCKS_PER_MB];
        self.grid.record_four_mv(mb_row, mb_col, mvs)?;
        for block_index in 0..LUMA_BLOCKS_PER_MB {
            let candidates = self
                .grid
                .predictor_candidates(mb_row, mb_col, block_index)?;
            let predictor = predict_motion_vector(candidates);
            let delta = decode_motion_vector_delta(br, MvMode::Forward, self.vop_fcode_forward)?;
            let mv =
                reconstruct_motion_vector(delta, predictor.x, predictor.y, self.vop_fcode_forward)?;
            mvs[block_index] = mv;
            self.grid.record(
                mb_row,
                mb_col,
                MbMvRecord {
                    content: MbMv::FourMv(mvs),
                    transparent: [false; 4],
                },
            )?;
        }
        Ok(mvs)
    }
}

fn interpolate_luma_block_into<S: Sample>(
    reference: &crate::media::video_coding::mpeg4::half_sample::ReferenceVop<'_, S>,
    mv: MotionVector,
    origin_x: i32,
    origin_y: i32,
    w: usize,
    h: usize,
    vop_rounding_type: u8,
    mode: crate::media::video_coding::mpeg4::bvop_prediction::BVopSampleMode,
    out: &mut [S],
) {
    match mode {
        crate::media::video_coding::mpeg4::bvop_prediction::BVopSampleMode::HalfPel => {
            crate::media::video_coding::mpeg4::half_sample::interpolate_block_into(
                reference,
                mv.x,
                mv.y,
                origin_x,
                origin_y,
                w,
                h,
                vop_rounding_type,
                out,
            );
        }
        crate::media::video_coding::mpeg4::bvop_prediction::BVopSampleMode::QuarterPel {
            bits_per_pixel,
        } => {
            crate::media::video_coding::mpeg4::quarter_sample::interpolate_block_qpel_into_any(
                reference,
                mv.x,
                mv.y,
                origin_x,
                origin_y,
                w,
                h,
                vop_rounding_type,
                bits_per_pixel,
                out,
            );
        }
    }
}

pub fn predict_luma_macroblock<S: Sample>(
    motion: PvopMbMotion,
    reference: &crate::media::video_coding::mpeg4::half_sample::ReferenceVop<'_, S>,
    mb_x: i32,
    mb_y: i32,
    vop_rounding_type: u8,
    mode: crate::media::video_coding::mpeg4::bvop_prediction::BVopSampleMode,
) -> Option<Vec<S>> {
    match motion {
        PvopMbMotion::Intra => None,
        PvopMbMotion::Skipped => {
            let mut out = vec![S::ZERO; 256];
            interpolate_luma_block_into(
                reference,
                MotionVector { x: 0, y: 0 },
                mb_x,
                mb_y,
                16,
                16,
                vop_rounding_type,
                mode,
                &mut out,
            );
            Some(out)
        }
        PvopMbMotion::OneMv(mv) => {
            let mut out = vec![S::ZERO; 256];
            interpolate_luma_block_into(
                reference,
                mv,
                mb_x,
                mb_y,
                16,
                16,
                vop_rounding_type,
                mode,
                &mut out,
            );
            Some(out)
        }
        PvopMbMotion::FourMv(mvs) => {
            let mut out = vec![S::ZERO; 256];
            let mut tile = vec![S::ZERO; 64];
            for (i, mv) in mvs.iter().enumerate() {
                let bx = mb_x + 8 * (i as i32 & 1);
                let by = mb_y + 8 * (i as i32 >> 1);
                interpolate_luma_block_into(
                    reference,
                    *mv,
                    bx,
                    by,
                    8,
                    8,
                    vop_rounding_type,
                    mode,
                    &mut tile,
                );
                let dst_col = 8 * (i & 1);
                let dst_row = 8 * (i >> 1);
                for r in 0..8 {
                    let dst = (dst_row + r) * 16 + dst_col;
                    out[dst..dst + 8].copy_from_slice(&tile[r * 8..r * 8 + 8]);
                }
            }
            Some(out)
        }
    }
}

pub fn chroma_mv_for_macroblock(
    motion: PvopMbMotion,
    mode: crate::media::video_coding::mpeg4::bvop_prediction::BVopSampleMode,
) -> Option<MotionVector> {
    let derive = |mvs: &[MotionVector]| match mode {
        crate::media::video_coding::mpeg4::bvop_prediction::BVopSampleMode::HalfPel => {
            crate::media::video_coding::mpeg4::chroma_mv::chroma_mv_from_luma_blocks(mvs).ok()
        }
        crate::media::video_coding::mpeg4::bvop_prediction::BVopSampleMode::QuarterPel {
            ..
        } => {
            crate::media::video_coding::mpeg4::chroma_mv::chroma_mv_from_luma_blocks_qpel(mvs).ok()
        }
    };
    match motion {
        PvopMbMotion::Intra => None,
        PvopMbMotion::Skipped => Some(MotionVector { x: 0, y: 0 }),
        PvopMbMotion::OneMv(mv) => derive(&[mv]),
        PvopMbMotion::FourMv(mvs) => derive(&mvs),
    }
}

pub fn predict_chroma_macroblock<S: Sample>(
    motion: PvopMbMotion,
    reference: &crate::media::video_coding::mpeg4::half_sample::ReferenceVop<'_, S>,
    cmb_x: i32,
    cmb_y: i32,
    vop_rounding_type: u8,
    mode: crate::media::video_coding::mpeg4::bvop_prediction::BVopSampleMode,
) -> Option<Vec<S>> {
    let mv = chroma_mv_for_macroblock(motion, mode)?;
    Some(
        crate::media::video_coding::mpeg4::half_sample::interpolate_block(
            reference,
            mv.x,
            mv.y,
            cmb_x,
            cmb_y,
            8,
            8,
            vop_rounding_type,
        ),
    )
}

pub fn predict_inter_macroblock<S: Sample>(
    motion: PvopMbMotion,
    luma_ref: &crate::media::video_coding::mpeg4::half_sample::ReferenceVop<'_, S>,
    cb_ref: &crate::media::video_coding::mpeg4::half_sample::ReferenceVop<'_, S>,
    cr_ref: &crate::media::video_coding::mpeg4::half_sample::ReferenceVop<'_, S>,
    mb_x: i32,
    mb_y: i32,
    vop_rounding_type: u8,
    mode: crate::media::video_coding::mpeg4::bvop_prediction::BVopSampleMode,
) -> Option<crate::media::video_coding::mpeg4::reconstruct::InterPredictionMacroblock> {
    use crate::media::video_coding::mpeg4::reconstruct::{
        InterPredictionMacroblock, MACROBLOCK_CHROMA_SIDE, MACROBLOCK_LUMA_SIDE,
    };
    if matches!(motion, PvopMbMotion::Intra) {
        return None;
    }
    let luma_flat = predict_luma_macroblock(motion, luma_ref, mb_x, mb_y, vop_rounding_type, mode)?;
    let cmb_x = mb_x / 2;
    let cmb_y = mb_y / 2;
    let cb_flat = predict_chroma_macroblock(motion, cb_ref, cmb_x, cmb_y, vop_rounding_type, mode)?;
    let cr_flat = predict_chroma_macroblock(motion, cr_ref, cmb_x, cmb_y, vop_rounding_type, mode)?;
    let mut out = InterPredictionMacroblock::zero();
    for y in 0..MACROBLOCK_LUMA_SIDE {
        for x in 0..MACROBLOCK_LUMA_SIDE {
            out.luma[y][x] = luma_flat[y * MACROBLOCK_LUMA_SIDE + x].working();
        }
    }
    for y in 0..MACROBLOCK_CHROMA_SIDE {
        for x in 0..MACROBLOCK_CHROMA_SIDE {
            out.cb[y][x] = cb_flat[y * MACROBLOCK_CHROMA_SIDE + x].working();
            out.cr[y][x] = cr_flat[y * MACROBLOCK_CHROMA_SIDE + x].working();
        }
    }
    Some(out)
}

pub fn reconstruct_pvop_macroblock<S: Sample>(
    motion: PvopMbMotion,
    luma_ref: &crate::media::video_coding::mpeg4::half_sample::ReferenceVop<'_, S>,
    cb_ref: &crate::media::video_coding::mpeg4::half_sample::ReferenceVop<'_, S>,
    cr_ref: &crate::media::video_coding::mpeg4::half_sample::ReferenceVop<'_, S>,
    residual: &crate::media::video_coding::mpeg4::block::InterMacroblock,
    mb_x: i32,
    mb_y: i32,
    vop_rounding_type: u8,
    mode: crate::media::video_coding::mpeg4::bvop_prediction::BVopSampleMode,
    bits_per_pixel: u32,
) -> Option<crate::media::video_coding::mpeg4::reconstruct::ReconstructedMacroblock> {
    let prediction = predict_inter_macroblock(
        motion,
        luma_ref,
        cb_ref,
        cr_ref,
        mb_x,
        mb_y,
        vop_rounding_type,
        mode,
    )?;
    Some(
        crate::media::video_coding::mpeg4::reconstruct::reconstruct_inter_macroblock(
            &prediction,
            residual,
            bits_per_pixel,
        ),
    )
}
