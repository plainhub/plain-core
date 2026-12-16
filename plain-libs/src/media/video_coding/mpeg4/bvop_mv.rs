// Adapted from oxideav-mpeg4video 0.1.12 for decoding (see SOURCE.json).
use crate::media::video_coding::mpeg4::bitreader::BitReader;
use crate::media::video_coding::mpeg4::block::InterMacroblock;
use crate::media::video_coding::mpeg4::bvop::{
    BVopMbHeader, BVopMbParseError, BVopMbType, BVopMotionVectors, BVopMvBody,
    decode_b_vop_mb_motion_vectors, parse_b_vop_mb_header,
};
use crate::media::video_coding::mpeg4::bvop_field_direct::{
    ColocatedFutureField, InterlacedDirectMvs, interlaced_direct_mvs, interlaced_direct_prediction,
};
use crate::media::video_coding::mpeg4::bvop_field_motion::{
    BVopFieldReferences, FieldMvDeltas, FieldReferenceFlags, FieldSampleMode,
    field_backward_prediction, field_bidirectional_prediction, field_forward_prediction,
};
use crate::media::video_coding::mpeg4::bvop_field_predictor::FieldPmvBank;
use crate::media::video_coding::mpeg4::bvop_prediction::{
    BVopMvPair, BVopPredictionMode, MB_SUB_BLOCKS,
};
use crate::media::video_coding::mpeg4::chroma_mv::{ChromaMvError, chroma_mv_from_luma_blocks};
use crate::media::video_coding::mpeg4::interlaced_information::FieldReference;
use crate::media::video_coding::mpeg4::motion::{
    DirectCoLocatedMv, DirectModeMv, DirectMvError, MotionVector, MotionVectorDelta,
    direct_mode_motion_vector, reconstruct_motion_vector,
};
use crate::media::video_coding::mpeg4::sample::Sample;
use crate::media::video_coding::mpeg4::vol::VolHeader;
use crate::media::video_coding::mpeg4::vop::VopCodingType;
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum BVopMvDriverError {
    Parse(BVopMbParseError),
    Direct(DirectMvError),
    Chroma(ChromaMvError),
    OutOfBounds { mb_row: usize, mb_col: usize },
    FieldPredictionUnsupported,
    Texture(crate::media::video_coding::mpeg4::block::BlockAssemblyError),
}
impl core::fmt::Display for BVopMvDriverError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            BVopMvDriverError::Parse(e) => write!(f, "b-vop macroblock decode failed: {e}"),
            BVopMvDriverError::Direct(e) => {
                write!(f, "b-vop direct-mode mv derivation failed: {e}")
            }
            BVopMvDriverError::Chroma(e) => {
                write!(f, "b-vop chroma-mv reduction failed: {e}")
            }
            BVopMvDriverError::OutOfBounds { mb_row, mb_col } => write!(
                f,
                "b-vop macroblock ({mb_row}, {mb_col}) is outside the VOP grid"
            ),
            BVopMvDriverError::FieldPredictionUnsupported => write!(
                f,
                "b-vop field-prediction is not handled by the progressive frame driver"
            ),
            BVopMvDriverError::Texture(e) => {
                write!(f, "b-vop residual texture decode failed: {e}")
            }
        }
    }
}
impl From<crate::media::video_coding::mpeg4::block::BlockAssemblyError> for BVopMvDriverError {
    fn from(e: crate::media::video_coding::mpeg4::block::BlockAssemblyError) -> Self {
        BVopMvDriverError::Texture(e)
    }
}
impl std::error::Error for BVopMvDriverError {}
impl From<BVopMbParseError> for BVopMvDriverError {
    fn from(e: BVopMbParseError) -> Self {
        BVopMvDriverError::Parse(e)
    }
}
impl From<DirectMvError> for BVopMvDriverError {
    fn from(e: DirectMvError) -> Self {
        BVopMvDriverError::Direct(e)
    }
}
impl From<ChromaMvError> for BVopMvDriverError {
    fn from(e: ChromaMvError) -> Self {
        BVopMvDriverError::Chroma(e)
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]

pub struct BVopMbDecode {
    pub mb_type: BVopMbType,
    pub prediction_mode: BVopPredictionMode,
    pub cbpb: Option<u8>,
    pub dbquant_delta: Option<i8>,
    pub mvs: [BVopMvPair; MB_SUB_BLOCKS],
    pub forward_chroma_mv: MotionVector,
    pub backward_chroma_mv: MotionVector,
}
#[derive(Debug, Clone, Copy)]

pub struct BVopAnchorPlanes<'a, S: Sample = u8> {
    pub forward_luma: &'a crate::media::video_coding::mpeg4::half_sample::ReferenceVop<'a, S>,
    pub backward_luma: &'a crate::media::video_coding::mpeg4::half_sample::ReferenceVop<'a, S>,
    pub forward_cb: &'a crate::media::video_coding::mpeg4::half_sample::ReferenceVop<'a, S>,
    pub backward_cb: &'a crate::media::video_coding::mpeg4::half_sample::ReferenceVop<'a, S>,
    pub forward_cr: &'a crate::media::video_coding::mpeg4::half_sample::ReferenceVop<'a, S>,
    pub backward_cr: &'a crate::media::video_coding::mpeg4::half_sample::ReferenceVop<'a, S>,
}
impl BVopMbDecode {
    pub fn reconstruct<S: Sample>(
        &self,
        anchors: &BVopAnchorPlanes<'_, S>,
        residual: &crate::media::video_coding::mpeg4::block::InterMacroblock,
        mb_origin_x: i32,
        mb_origin_y: i32,
        vop_rounding_type: u8,
        mode: crate::media::video_coding::mpeg4::bvop_prediction::BVopSampleMode,
        bits_per_pixel: u32,
    ) -> crate::media::video_coding::mpeg4::reconstruct::ReconstructedMacroblock {
        crate::media::video_coding::mpeg4::bvop_prediction::reconstruct_b_vop_macroblock(
            anchors.forward_luma,
            anchors.backward_luma,
            anchors.forward_cb,
            anchors.backward_cb,
            anchors.forward_cr,
            anchors.backward_cr,
            &self.mvs,
            self.forward_chroma_mv,
            self.backward_chroma_mv,
            residual,
            mb_origin_x,
            mb_origin_y,
            vop_rounding_type,
            mode,
            self.prediction_mode,
            bits_per_pixel,
        )
    }
}
impl BVopMbDecode {
    pub fn luma_sample_mode(
        &self,
        vol_mode: crate::media::video_coding::mpeg4::bvop_prediction::BVopSampleMode,
    ) -> crate::media::video_coding::mpeg4::bvop_prediction::BVopSampleMode {
        vol_mode
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]

pub struct CoLocatedAnchor {
    pub skipped: bool,
    pub mvs: [DirectCoLocatedMv; MB_SUB_BLOCKS],
}
impl CoLocatedAnchor {
    pub fn uniform(skipped: bool, mv: DirectCoLocatedMv) -> Self {
        Self {
            skipped,
            mvs: [mv; MB_SUB_BLOCKS],
        }
    }
}
impl Default for CoLocatedAnchor {
    fn default() -> Self {
        Self::uniform(false, DirectCoLocatedMv::TransparentOrAbsent)
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]

pub struct BVopTextureParams {
    pub base_quantiser_scale: u32,
    pub alternate_vertical_scan: bool,
    pub max_quantiser_scale: u32,
    pub bits_per_pixel: u32,
    pub quant_type: bool,
}
#[derive(Debug, Clone)]

pub struct BVopMbTexturedDecode {
    pub motion: BVopMbDecode,
    pub residual: InterMacroblock,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]

pub enum BVopFieldMode {
    Forward(FieldMvDeltas),
    Backward(FieldMvDeltas),
    Bidirectional([MotionVector; 4]),
}
#[derive(Debug, Clone)]

pub struct BVopFieldMbDecode {
    pub mode: BVopFieldMode,
    pub references: FieldReferenceFlags,
    pub cbpb: Option<u8>,
    pub dbquant_delta: Option<i8>,
    pub bank_before: FieldPmvBank,
}
impl BVopFieldMbDecode {
    pub fn reconstruct<S: Sample>(
        &self,
        references: &BVopFieldReferences<'_, S>,
        residual: &InterMacroblock,
        mb_origin_x: i32,
        mb_origin_y: i32,
        vop_rounding_type: u8,
        sample_mode: FieldSampleMode,
        bits_per_pixel: u32,
    ) -> crate::media::video_coding::mpeg4::reconstruct::ReconstructedMacroblock {
        let mut bank = self.bank_before;
        let prediction = match self.mode {
            BVopFieldMode::Forward(deltas) => field_forward_prediction(
                &mut bank,
                deltas,
                references,
                self.references,
                mb_origin_x,
                mb_origin_y,
                vop_rounding_type,
                sample_mode,
            ),
            BVopFieldMode::Backward(deltas) => field_backward_prediction(
                &mut bank,
                deltas,
                references,
                self.references,
                mb_origin_x,
                mb_origin_y,
                vop_rounding_type,
                sample_mode,
            ),
            BVopFieldMode::Bidirectional(mvd) => field_bidirectional_prediction(
                &mut bank,
                mvd,
                references,
                self.references,
                mb_origin_x,
                mb_origin_y,
                vop_rounding_type,
                sample_mode,
            ),
        };
        crate::media::video_coding::mpeg4::reconstruct::reconstruct_inter_macroblock(
            &prediction,
            residual,
            bits_per_pixel,
        )
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]

pub struct ColocatedFutureFieldMvs {
    pub top: ColocatedFutureField,
    pub bottom: ColocatedFutureField,
}
impl ColocatedFutureFieldMvs {
    pub fn from_field_motion(
        field_mvs: crate::media::video_coding::mpeg4::field_motion::FieldMotionVectors,
        top_field_reference: FieldReference,
        bottom_field_reference: FieldReference,
    ) -> Self {
        Self {
            top: ColocatedFutureField {
                mv: field_mvs.top,
                reference_field: top_field_reference,
            },
            bottom: ColocatedFutureField {
                mv: field_mvs.bottom,
                reference_field: bottom_field_reference,
            },
        }
    }
}
#[derive(Debug, Clone, Copy)]

pub struct BVopInterlacedDirectMbDecode {
    pub mvs: InterlacedDirectMvs,
    pub forward_top_ref: FieldReference,
    pub forward_bottom_ref: FieldReference,
    pub cbpb: Option<u8>,
    pub dbquant_delta: Option<i8>,
}
impl BVopInterlacedDirectMbDecode {
    pub fn reconstruct<S: Sample>(
        &self,
        references: &BVopFieldReferences<'_, S>,
        residual: &InterMacroblock,
        mb_origin_x: i32,
        mb_origin_y: i32,
        field_mode: FieldSampleMode,
        bits_per_pixel: u32,
    ) -> crate::media::video_coding::mpeg4::reconstruct::ReconstructedMacroblock {
        let prediction = interlaced_direct_prediction(
            self.mvs,
            self.forward_top_ref,
            self.forward_bottom_ref,
            references,
            mb_origin_x,
            mb_origin_y,
            0,
            field_mode,
        );
        crate::media::video_coding::mpeg4::reconstruct::reconstruct_inter_macroblock(
            &prediction,
            residual,
            bits_per_pixel,
        )
    }
}
#[derive(Debug, Clone, Copy)]

pub struct BVopInterlacedAnchor {
    pub progressive: CoLocatedAnchor,
    pub future_field_mvs: Option<ColocatedFutureFieldMvs>,
    pub top_field_first: bool,
}
#[derive(Debug, Clone)]

pub enum BVopInterlacedMb {
    Progressive(BVopMbDecode),
    Field(BVopFieldMbDecode),
    InterlacedDirect(BVopInterlacedDirectMbDecode),
}
impl BVopInterlacedMb {
    pub fn cbpb(&self) -> Option<u8> {
        match self {
            BVopInterlacedMb::Progressive(d) => d.cbpb,
            BVopInterlacedMb::Field(d) => d.cbpb,
            BVopInterlacedMb::InterlacedDirect(d) => d.cbpb,
        }
    }
    pub fn dbquant_delta(&self) -> Option<i8> {
        match self {
            BVopInterlacedMb::Progressive(d) => d.dbquant_delta,
            BVopInterlacedMb::Field(d) => d.dbquant_delta,
            BVopInterlacedMb::InterlacedDirect(d) => d.dbquant_delta,
        }
    }
}
#[derive(Debug, Clone)]

pub struct BVopInterlacedTexturedDecode {
    pub motion: BVopInterlacedMb,
    pub residual: InterMacroblock,
}
impl BVopInterlacedTexturedDecode {
    pub fn reconstruct<S: Sample>(
        &self,
        progressive_anchors: &BVopAnchorPlanes<'_, S>,
        progressive_mode: crate::media::video_coding::mpeg4::bvop_prediction::BVopSampleMode,
        field_references: &BVopFieldReferences<'_, S>,
        field_mode: FieldSampleMode,
        mb_origin_x: i32,
        mb_origin_y: i32,
        vop_rounding_type: u8,
        bits_per_pixel: u32,
    ) -> crate::media::video_coding::mpeg4::reconstruct::ReconstructedMacroblock {
        match &self.motion {
            BVopInterlacedMb::Progressive(d) => d.reconstruct(
                progressive_anchors,
                &self.residual,
                mb_origin_x,
                mb_origin_y,
                vop_rounding_type,
                progressive_mode,
                bits_per_pixel,
            ),
            BVopInterlacedMb::Field(d) => d.reconstruct(
                field_references,
                &self.residual,
                mb_origin_x,
                mb_origin_y,
                vop_rounding_type,
                field_mode,
                bits_per_pixel,
            ),
            BVopInterlacedMb::InterlacedDirect(d) => d.reconstruct(
                field_references,
                &self.residual,
                mb_origin_x,
                mb_origin_y,
                field_mode,
                bits_per_pixel,
            ),
        }
    }
}
#[derive(Debug, Clone)]

pub struct BVopMvDriver {
    mb_rows: usize,
    mb_cols: usize,
    vop_fcode_forward: u8,
    vop_fcode_backward: u8,
    trb: i32,
    trd: i32,
    quarter_sample: bool,
    field_predictor: FieldPmvBank,
}
impl BVopMvDriver {
    pub fn new(
        mb_rows: usize,
        mb_cols: usize,
        vop_fcode_forward: u8,
        vop_fcode_backward: u8,
        trb: i32,
        trd: i32,
    ) -> Self {
        Self {
            mb_rows,
            mb_cols,
            vop_fcode_forward,
            vop_fcode_backward,
            trb,
            trd,
            quarter_sample: false,
            field_predictor: FieldPmvBank::with_fcodes(vop_fcode_forward, vop_fcode_backward),
        }
    }
    pub fn with_quarter_sample(mut self, quarter_sample: bool) -> Self {
        self.quarter_sample = quarter_sample;
        self
    }
    pub fn start_row(&mut self) {
        self.field_predictor.reset_row();
    }

    pub fn decode_macroblock(
        &mut self,
        br: &mut BitReader<'_>,
        vol: &VolHeader,
        vop_coding_type: VopCodingType,
        mb_row: usize,
        mb_col: usize,
        co_located_skipped: bool,
        co_located_mvs: [DirectCoLocatedMv; MB_SUB_BLOCKS],
    ) -> Result<BVopMbDecode, BVopMvDriverError> {
        if mb_row >= self.mb_rows || mb_col >= self.mb_cols {
            return Err(BVopMvDriverError::OutOfBounds { mb_row, mb_col });
        }
        let header = parse_b_vop_mb_header(br, vol, vop_coding_type)?;
        if co_located_skipped {
            return self.decode_co_located_skipped(br, &header, co_located_mvs);
        }
        let field_predicted = header.interlaced_info.as_ref().is_some_and(|info| {
            info.field_prediction
                .is_some_and(|fp| fp.forward.is_some() || fp.backward.is_some())
        });
        if field_predicted {
            return Err(BVopMvDriverError::FieldPredictionUnsupported);
        }
        match header.mb_type {
            BVopMbType::Direct => self.decode_direct(br, &header, co_located_mvs),
            BVopMbType::Forward => self.decode_forward(br, &header),
            BVopMbType::Backward => self.decode_backward(br, &header),
            BVopMbType::Interpolated => self.decode_bidirectional(br, &header),
        }
    }
    fn field_from_header(
        &mut self,
        br: &mut BitReader<'_>,
        header: &BVopMbHeader,
        field: &crate::media::video_coding::mpeg4::interlaced_information::FieldPrediction,
    ) -> Result<BVopFieldMbDecode, BVopMvDriverError> {
        if header.mb_type == BVopMbType::Direct {
            return Err(BVopMvDriverError::FieldPredictionUnsupported);
        }
        let references = field_reference_flags(field);
        let bank_before = self.field_predictor;
        let bodies = decode_b_vop_mb_motion_vectors(
            br,
            header.mb_type,
            true,
            self.vop_fcode_forward,
            self.vop_fcode_backward,
        )?;
        let mode = self.apply_field_bodies(header.mb_type, &bodies)?;
        Ok(BVopFieldMbDecode {
            mode,
            references,
            cbpb: header.cbpb,
            dbquant_delta: header.dbquant_delta,
            bank_before,
        })
    }
    fn apply_field_bodies(
        &mut self,
        mb_type: BVopMbType,
        bodies: &BVopMotionVectors,
    ) -> Result<BVopFieldMode, BVopMvDriverError> {
        match mb_type {
            BVopMbType::Forward => {
                let deltas = field_deltas(bodies.forward)?;
                self.field_predictor
                    .field_forward(deltas.top, deltas.bottom);
                Ok(BVopFieldMode::Forward(deltas))
            }
            BVopMbType::Backward => {
                let deltas = field_deltas(bodies.backward)?;
                self.field_predictor
                    .field_backward(deltas.top, deltas.bottom);
                Ok(BVopFieldMode::Backward(deltas))
            }
            BVopMbType::Interpolated => {
                let fwd = field_deltas(bodies.forward)?;
                let bwd = field_deltas(bodies.backward)?;
                let mvd = [fwd.top, fwd.bottom, bwd.top, bwd.bottom];
                self.field_predictor.field_bidirectional(mvd);
                Ok(BVopFieldMode::Bidirectional(mvd))
            }
            BVopMbType::Direct => Err(BVopMvDriverError::FieldPredictionUnsupported),
        }
    }

    fn interlaced_direct_from_header(
        &mut self,
        br: &mut BitReader<'_>,
        header: &BVopMbHeader,
        future_field_mvs: ColocatedFutureFieldMvs,
        top_field_first: bool,
    ) -> Result<BVopInterlacedDirectMbDecode, BVopMvDriverError> {
        if header.mb_type != BVopMbType::Direct {
            return Err(BVopMvDriverError::FieldPredictionUnsupported);
        }
        let delta = if header.mb_type_present {
            let bodies = decode_b_vop_mb_motion_vectors(
                br,
                BVopMbType::Direct,
                false,
                self.vop_fcode_forward,
                self.vop_fcode_backward,
            )?;
            bodies.direct.unwrap_or(MotionVectorDelta { dx: 0, dy: 0 })
        } else {
            MotionVectorDelta { dx: 0, dy: 0 }
        };
        let delta_mv = MotionVector {
            x: delta.dx,
            y: delta.dy,
        };
        let mvs = interlaced_direct_mvs(
            future_field_mvs.top,
            future_field_mvs.bottom,
            delta_mv,
            self.trb,
            self.trd,
            top_field_first,
        );
        Ok(BVopInterlacedDirectMbDecode {
            mvs,
            forward_top_ref: future_field_mvs.top.reference_field,
            forward_bottom_ref: future_field_mvs.bottom.reference_field,
            cbpb: header.cbpb,
            dbquant_delta: header.dbquant_delta,
        })
    }
    pub fn decode_interlaced_macroblock(
        &mut self,
        br: &mut BitReader<'_>,
        vol: &VolHeader,
        vop_coding_type: VopCodingType,
        mb_row: usize,
        mb_col: usize,
        anchor: BVopInterlacedAnchor,
    ) -> Result<(BVopInterlacedMb, bool), BVopMvDriverError> {
        if mb_row >= self.mb_rows || mb_col >= self.mb_cols {
            return Err(BVopMvDriverError::OutOfBounds { mb_row, mb_col });
        }
        let header = parse_b_vop_mb_header(br, vol, vop_coding_type)?;
        let field_dct = header
            .interlaced_info
            .as_ref()
            .and_then(|info| info.dct_type)
            .map(|d| {
                matches!(
                    d,
                    crate::media::video_coding::mpeg4::interlaced_information::DctType::Field
                )
            })
            .unwrap_or(false);
        if anchor.progressive.skipped {
            return self
                .decode_co_located_skipped(br, &header, anchor.progressive.mvs)
                .map(|d| (BVopInterlacedMb::Progressive(d), field_dct));
        }
        let field = header
            .interlaced_info
            .as_ref()
            .and_then(|info| info.field_prediction)
            .filter(|fp| fp.forward.is_some() || fp.backward.is_some());
        if let Some(field) = field
            && header.mb_type != BVopMbType::Direct
        {
            return self
                .field_from_header(br, &header, &field)
                .map(|d| (BVopInterlacedMb::Field(d), field_dct));
        }
        if header.mb_type == BVopMbType::Direct {
            if let Some(future) = anchor.future_field_mvs {
                return self
                    .interlaced_direct_from_header(br, &header, future, anchor.top_field_first)
                    .map(|d| (BVopInterlacedMb::InterlacedDirect(d), field_dct));
            }
            return self
                .decode_direct(br, &header, anchor.progressive.mvs)
                .map(|d| (BVopInterlacedMb::Progressive(d), field_dct));
        }
        match header.mb_type {
            BVopMbType::Forward => self.decode_forward(br, &header),
            BVopMbType::Backward => self.decode_backward(br, &header),
            BVopMbType::Interpolated => self.decode_bidirectional(br, &header),
            BVopMbType::Direct => unreachable!("Direct handled above"),
        }
        .map(|d| (BVopInterlacedMb::Progressive(d), field_dct))
    }
    fn decode_co_located_skipped(
        &mut self,
        br: &mut BitReader<'_>,
        header: &BVopMbHeader,
        co_located_mvs: [DirectCoLocatedMv; MB_SUB_BLOCKS],
    ) -> Result<BVopMbDecode, BVopMvDriverError> {
        if !header.mb_type_present {
            let zero_delta = MotionVectorDelta { dx: 0, dy: 0 };
            let mvs = self.direct_mvs(co_located_mvs, zero_delta)?;
            let (fwd_chroma, bwd_chroma) = direct_chroma_mvs(&mvs, self.quarter_sample)?;
            return Ok(BVopMbDecode {
                mb_type: BVopMbType::Direct,
                prediction_mode: BVopPredictionMode::Direct,
                cbpb: header.cbpb,
                dbquant_delta: header.dbquant_delta,
                mvs,
                forward_chroma_mv: fwd_chroma,
                backward_chroma_mv: bwd_chroma,
            });
        }
        let _ = decode_b_vop_mb_motion_vectors(
            br,
            header.mb_type,
            false,
            self.vop_fcode_forward,
            self.vop_fcode_backward,
        )?;
        let zero = MotionVector { x: 0, y: 0 };
        let mvs = [BVopMvPair {
            forward: zero,
            backward: zero,
        }; MB_SUB_BLOCKS];
        self.field_predictor.set_frame_forward(zero);
        Ok(BVopMbDecode {
            mb_type: BVopMbType::Forward,
            prediction_mode: BVopPredictionMode::ForwardOnly,
            cbpb: header.cbpb,
            dbquant_delta: header.dbquant_delta,
            mvs,
            forward_chroma_mv: zero,
            backward_chroma_mv: zero,
        })
    }
    fn decode_direct(
        &mut self,
        br: &mut BitReader<'_>,
        header: &BVopMbHeader,
        co_located_mvs: [DirectCoLocatedMv; MB_SUB_BLOCKS],
    ) -> Result<BVopMbDecode, BVopMvDriverError> {
        let delta = if header.mb_type_present {
            let bodies = decode_b_vop_mb_motion_vectors(
                br,
                BVopMbType::Direct,
                false,
                self.vop_fcode_forward,
                self.vop_fcode_backward,
            )?;
            bodies.direct.unwrap_or(MotionVectorDelta { dx: 0, dy: 0 })
        } else {
            MotionVectorDelta { dx: 0, dy: 0 }
        };
        let mvs = self.direct_mvs(co_located_mvs, delta)?;
        let (fwd_chroma, bwd_chroma) = direct_chroma_mvs(&mvs, self.quarter_sample)?;
        Ok(BVopMbDecode {
            mb_type: BVopMbType::Direct,
            prediction_mode: BVopPredictionMode::Direct,
            cbpb: header.cbpb,
            dbquant_delta: header.dbquant_delta,
            mvs,
            forward_chroma_mv: fwd_chroma,
            backward_chroma_mv: bwd_chroma,
        })
    }
    fn decode_forward(
        &mut self,
        br: &mut BitReader<'_>,
        header: &BVopMbHeader,
    ) -> Result<BVopMbDecode, BVopMvDriverError> {
        let bodies = decode_b_vop_mb_motion_vectors(
            br,
            BVopMbType::Forward,
            false,
            self.vop_fcode_forward,
            self.vop_fcode_backward,
        )?;
        let delta = frame_delta(bodies.forward)?;
        let pred = self
            .field_predictor
            .get(crate::media::video_coding::mpeg4::bvop_field_predictor::PMV_TOP_FWD);
        let mv = reconstruct_motion_vector(delta, pred.x, pred.y, self.vop_fcode_forward)
            .map_err(BVopMbParseError::Motion)?;
        self.field_predictor.set_frame_forward(mv);
        let mvs = replicated_pair(mv, MotionVector { x: 0, y: 0 });
        let fwd_chroma = self.chroma_from(&[mv])?;
        Ok(BVopMbDecode {
            mb_type: BVopMbType::Forward,
            prediction_mode: BVopPredictionMode::ForwardOnly,
            cbpb: header.cbpb,
            dbquant_delta: header.dbquant_delta,
            mvs,
            forward_chroma_mv: fwd_chroma,
            backward_chroma_mv: MotionVector { x: 0, y: 0 },
        })
    }
    fn decode_backward(
        &mut self,
        br: &mut BitReader<'_>,
        header: &BVopMbHeader,
    ) -> Result<BVopMbDecode, BVopMvDriverError> {
        let bodies = decode_b_vop_mb_motion_vectors(
            br,
            BVopMbType::Backward,
            false,
            self.vop_fcode_forward,
            self.vop_fcode_backward,
        )?;
        let delta = frame_delta(bodies.backward)?;
        let pred = self
            .field_predictor
            .get(crate::media::video_coding::mpeg4::bvop_field_predictor::PMV_TOP_BWD);
        let mv = reconstruct_motion_vector(delta, pred.x, pred.y, self.vop_fcode_backward)
            .map_err(BVopMbParseError::Motion)?;
        self.field_predictor.set_frame_backward(mv);
        let mvs = replicated_pair(MotionVector { x: 0, y: 0 }, mv);
        let bwd_chroma = self.chroma_from(&[mv])?;
        Ok(BVopMbDecode {
            mb_type: BVopMbType::Backward,
            prediction_mode: BVopPredictionMode::BackwardOnly,
            cbpb: header.cbpb,
            dbquant_delta: header.dbquant_delta,
            mvs,
            forward_chroma_mv: MotionVector { x: 0, y: 0 },
            backward_chroma_mv: bwd_chroma,
        })
    }
    fn decode_bidirectional(
        &mut self,
        br: &mut BitReader<'_>,
        header: &BVopMbHeader,
    ) -> Result<BVopMbDecode, BVopMvDriverError> {
        let bodies = decode_b_vop_mb_motion_vectors(
            br,
            BVopMbType::Interpolated,
            false,
            self.vop_fcode_forward,
            self.vop_fcode_backward,
        )?;
        let fwd_delta = frame_delta(bodies.forward)?;
        let bwd_delta = frame_delta(bodies.backward)?;
        let fwd_pred = self
            .field_predictor
            .get(crate::media::video_coding::mpeg4::bvop_field_predictor::PMV_TOP_FWD);
        let bwd_pred = self
            .field_predictor
            .get(crate::media::video_coding::mpeg4::bvop_field_predictor::PMV_TOP_BWD);
        let fwd_mv =
            reconstruct_motion_vector(fwd_delta, fwd_pred.x, fwd_pred.y, self.vop_fcode_forward)
                .map_err(BVopMbParseError::Motion)?;
        let bwd_mv =
            reconstruct_motion_vector(bwd_delta, bwd_pred.x, bwd_pred.y, self.vop_fcode_backward)
                .map_err(BVopMbParseError::Motion)?;
        self.field_predictor.set_frame_forward(fwd_mv);
        self.field_predictor.set_frame_backward(bwd_mv);
        let mvs = replicated_pair(fwd_mv, bwd_mv);
        let fwd_chroma = self.chroma_from(&[fwd_mv])?;
        let bwd_chroma = self.chroma_from(&[bwd_mv])?;
        Ok(BVopMbDecode {
            mb_type: BVopMbType::Interpolated,
            prediction_mode: BVopPredictionMode::Bidirectional,
            cbpb: header.cbpb,
            dbquant_delta: header.dbquant_delta,
            mvs,
            forward_chroma_mv: fwd_chroma,
            backward_chroma_mv: bwd_chroma,
        })
    }
    fn chroma_from(
        &self,
        mvs: &[MotionVector],
    ) -> Result<MotionVector, crate::media::video_coding::mpeg4::chroma_mv::ChromaMvError> {
        if self.quarter_sample {
            crate::media::video_coding::mpeg4::chroma_mv::chroma_mv_from_luma_blocks_qpel(mvs)
        } else {
            chroma_mv_from_luma_blocks(mvs)
        }
    }
    fn direct_mvs(
        &self,
        co_located_mvs: [DirectCoLocatedMv; MB_SUB_BLOCKS],
        delta: MotionVectorDelta,
    ) -> Result<[BVopMvPair; MB_SUB_BLOCKS], BVopMvDriverError> {
        let zero = MotionVector { x: 0, y: 0 };
        let mut out = [BVopMvPair {
            forward: zero,
            backward: zero,
        }; MB_SUB_BLOCKS];
        for (pair, co_located) in out.iter_mut().zip(co_located_mvs) {
            let DirectModeMv { forward, backward } =
                direct_mode_motion_vector(co_located, delta, self.trb, self.trd)?;
            *pair = BVopMvPair { forward, backward };
        }
        Ok(out)
    }
}
fn direct_chroma_mvs(
    mvs: &[BVopMvPair; MB_SUB_BLOCKS],
    quarter_sample: bool,
) -> Result<(MotionVector, MotionVector), BVopMvDriverError> {
    let fwd: [MotionVector; MB_SUB_BLOCKS] = [
        mvs[0].forward,
        mvs[1].forward,
        mvs[2].forward,
        mvs[3].forward,
    ];
    let bwd: [MotionVector; MB_SUB_BLOCKS] = [
        mvs[0].backward,
        mvs[1].backward,
        mvs[2].backward,
        mvs[3].backward,
    ];
    if quarter_sample {
        Ok((
            crate::media::video_coding::mpeg4::chroma_mv::chroma_mv_from_luma_blocks_qpel(&fwd)?,
            crate::media::video_coding::mpeg4::chroma_mv::chroma_mv_from_luma_blocks_qpel(&bwd)?,
        ))
    } else {
        Ok((
            chroma_mv_from_luma_blocks(&fwd)?,
            chroma_mv_from_luma_blocks(&bwd)?,
        ))
    }
}
fn field_reference_flags(
    fp: &crate::media::video_coding::mpeg4::interlaced_information::FieldPrediction,
) -> FieldReferenceFlags {
    let (forward_top, forward_bottom) = fp
        .forward
        .unwrap_or((FieldReference::Top, FieldReference::Top));
    let (backward_top, backward_bottom) = fp
        .backward
        .unwrap_or((FieldReference::Top, FieldReference::Top));
    FieldReferenceFlags {
        forward_top,
        forward_bottom,
        backward_top,
        backward_bottom,
    }
}
fn field_deltas(body: Option<BVopMvBody>) -> Result<FieldMvDeltas, BVopMvDriverError> {
    match body {
        Some(BVopMvBody::Field(pair)) => Ok(FieldMvDeltas {
            top: MotionVector {
                x: pair.top.dx,
                y: pair.top.dy,
            },
            bottom: MotionVector {
                x: pair.bottom.dx,
                y: pair.bottom.dy,
            },
        }),
        Some(BVopMvBody::Frame(_)) | None => Err(BVopMvDriverError::FieldPredictionUnsupported),
    }
}
fn frame_delta(body: Option<BVopMvBody>) -> Result<MotionVectorDelta, BVopMvDriverError> {
    match body {
        Some(BVopMvBody::Frame(delta)) => Ok(delta),
        Some(BVopMvBody::Field(_)) => Err(BVopMvDriverError::FieldPredictionUnsupported),
        None => Ok(MotionVectorDelta { dx: 0, dy: 0 }),
    }
}
fn replicated_pair(forward: MotionVector, backward: MotionVector) -> [BVopMvPair; MB_SUB_BLOCKS] {
    [BVopMvPair { forward, backward }; MB_SUB_BLOCKS]
}
