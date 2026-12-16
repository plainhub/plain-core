// Adapted from oxideav-mpeg4video 0.1.12 for decoding (see SOURCE.json).
use crate::media::video_coding::mpeg4::bitreader::BitReader;
use crate::media::video_coding::mpeg4::block::InterMacroblock;
use crate::media::video_coding::mpeg4::bvop_prediction::BVopSampleMode;
use crate::media::video_coding::mpeg4::frame_decode::{
    FrameDecodeError, PVopMbContent, SGmcMbContent,
};
use crate::media::video_coding::mpeg4::framestore::DecodedFrame;
use crate::media::video_coding::mpeg4::pvop_mv::PvopMbMotion;
use crate::media::video_coding::mpeg4::sequence::SequenceDecoder;
use crate::media::video_coding::mpeg4::vol::{
    SpriteEnable, VIDEO_OBJECT_LAYER_START_CODE_MAX, VIDEO_OBJECT_LAYER_START_CODE_MIN,
    VIDEO_OBJECT_START_CODE_MAX, VIDEO_OBJECT_START_CODE_MIN, VISUAL_OBJECT_SEQUENCE_END_CODE,
    VISUAL_OBJECT_SEQUENCE_START_CODE, VISUAL_OBJECT_START_CODE, VolHeader, VolParseError,
    parse_video_object_layer, parse_visual_object_header, parse_visual_object_sequence_header,
};
use crate::media::video_coding::mpeg4::vop::{
    GROUP_OF_VOP_START_CODE, VOP_START_CODE, VopCodingType, VopContext, VopHeader, VopParseError,
    parse_group_of_vop_header, parse_vop_header_body,
};
use crate::media::video_coding::mpeg4::vop_decode::{
    AnchorMbMotion, VopDecodeError, decode_b_vop_interlaced_macroblocks, decode_b_vop_macroblocks,
    decode_i_vop_macroblocks, decode_p_vop_macroblocks, decode_s_gmc_vop_macroblocks,
    vop_mb_dimensions,
};
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum StreamDecodeError {
    Vol(VolParseError),
    Vop(VopParseError),
    VopDecode(VopDecodeError),
    Frame(FrameDecodeError),
    InvalidPicture,
    MissingVol,
    ShortHeader(crate::media::video_coding::mpeg4::short_header::ShortHeaderError),
    MissingAnchor,
    BadTemporalReference { trb: i64, trd: i64 },
    MissingNewpredReference { vop_id: u16 },
}
impl core::fmt::Display for StreamDecodeError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            StreamDecodeError::Vol(e) => write!(f, "stream decode: configuration header: {e}"),
            StreamDecodeError::Vop(e) => write!(f, "stream decode: VOP header: {e}"),
            StreamDecodeError::VopDecode(e) => write!(f, "stream decode: macroblock layer: {e}"),
            StreamDecodeError::Frame(e) => write!(f, "stream decode: frame assembly: {e:?}"),
            StreamDecodeError::ShortHeader(e) => write!(f, "stream decode: {e}"),
            StreamDecodeError::InvalidPicture => f.write_str("Invalid MPEG-4 picture"),
            StreamDecodeError::MissingVol => {
                write!(f, "stream decode: VOP before any video_object_layer header")
            }
            StreamDecodeError::MissingAnchor => {
                write!(f, "stream decode: VOP references a missing anchor frame")
            }
            StreamDecodeError::BadTemporalReference { trb, trd } => write!(
                f,
                "stream decode: inconsistent B-VOP temporal references (TRB {trb}, TRD {trd})"
            ),
            StreamDecodeError::MissingNewpredReference { vop_id } => write!(
                f,
                "stream decode: NEWPRED reference vop_id {vop_id} is not in the reference memory"
            ),
        }
    }
}
impl std::error::Error for StreamDecodeError {}
impl From<crate::media::video_coding::mpeg4::short_header::ShortHeaderError> for StreamDecodeError {
    fn from(e: crate::media::video_coding::mpeg4::short_header::ShortHeaderError) -> Self {
        StreamDecodeError::ShortHeader(e)
    }
}
impl From<VolParseError> for StreamDecodeError {
    fn from(e: VolParseError) -> Self {
        StreamDecodeError::Vol(e)
    }
}
impl From<VopParseError> for StreamDecodeError {
    fn from(e: VopParseError) -> Self {
        StreamDecodeError::Vop(e)
    }
}
impl From<VopDecodeError> for StreamDecodeError {
    fn from(e: VopDecodeError) -> Self {
        StreamDecodeError::VopDecode(e)
    }
}
impl From<FrameDecodeError> for StreamDecodeError {
    fn from(e: FrameDecodeError) -> Self {
        StreamDecodeError::Frame(e)
    }
}
#[derive(Debug, Default)]
pub struct Mpeg4VideoDecoder {
    profile_level: u8,
    vol: Option<VolHeader>,
    sequence: SequenceDecoder,
    anchor_motion: Option<Vec<AnchorMbMotion>>,
    sync_sec: u64,
    b_base_sec: u64,
    prev_anchor_ticks: Option<i64>,
    last_anchor_ticks: Option<i64>,
    sprite: Option<crate::media::video_coding::mpeg4::static_sprite::SpritePlanes>,
    newpred_memory: std::collections::VecDeque<(u16, DecodedFrame)>,
    video_object_id: u8,
    layer: Option<(u8, u8)>,
}
pub const NEWPRED_MEMORY_VOPS: usize = 16;
impl Mpeg4VideoDecoder {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn decode(&mut self, data: &[u8]) -> Result<Vec<DecodedFrame>, StreamDecodeError> {
        let mut out = Vec::new();
        if super::short_header::is_short_header_picture_start(data, 0) {
            self.decode_short_header_unit(data, &mut out)?;
            return Ok(out);
        }
        let starts = scan_start_codes(data);
        if starts.len() > 64 {
            return Err(StreamDecodeError::InvalidPicture);
        }
        for (idx, &start) in starts.iter().enumerate() {
            if out.len() > 1 {
                return Err(StreamDecodeError::InvalidPicture);
            }
            let end = starts.get(idx + 1).copied().unwrap_or(data.len());
            let unit = &data[start..end];
            self.decode_unit(unit, &mut out)?;
        }
        Ok(out)
    }
    pub fn flush(&mut self) -> Vec<DecodedFrame> {
        self.sequence.flush()
    }
    fn decode_short_header_unit(
        &mut self,
        unit: &[u8],
        out: &mut Vec<DecodedFrame>,
    ) -> Result<(), StreamDecodeError> {
        let mut br = BitReader::new(unit);
        let pic =
            crate::media::video_coding::mpeg4::short_header::parse_short_header_picture(&mut br)?;
        let entries =
            crate::media::video_coding::mpeg4::short_header::decode_short_header_macroblocks(
                &mut br, &pic,
            )?;
        let (mb_width, mb_height) = pic.source_format.mb_dimensions();
        match pic.coding_type {
            VopCodingType::I => {
                let mbs =
                    crate::media::video_coding::mpeg4::short_header::intra_macroblocks(&entries)
                        .expect("an I picture decodes to intra macroblocks only");
                out.extend(self.sequence.push_i_vop(mb_width, mb_height, &mbs)?);
            }
            _ => {
                if self.sequence.store().p_vop_reference().is_none() {
                    return Err(StreamDecodeError::MissingAnchor);
                }
                out.extend(self.sequence.push_p_vop(
                    mb_width,
                    mb_height,
                    &entries,
                    0,
                    BVopSampleMode::HalfPel,
                    8,
                )?);
            }
        }
        self.anchor_motion = None;
        Ok(())
    }
    fn decode_unit(
        &mut self,
        unit: &[u8],
        out: &mut Vec<DecodedFrame>,
    ) -> Result<(), StreamDecodeError> {
        let code = u32::from_be_bytes([unit[0], unit[1], unit[2], unit[3]]);
        match code {
            VISUAL_OBJECT_SEQUENCE_START_CODE => {
                self.profile_level = parse_visual_object_sequence_header(unit)?;
            }
            VISUAL_OBJECT_SEQUENCE_END_CODE => {}
            VISUAL_OBJECT_START_CODE => {
                let _ = parse_visual_object_header(unit)?;
            }
            VIDEO_OBJECT_START_CODE_MIN..=VIDEO_OBJECT_START_CODE_MAX => {
                self.video_object_id = (code - VIDEO_OBJECT_START_CODE_MIN) as u8;
            }
            VIDEO_OBJECT_LAYER_START_CODE_MIN..=VIDEO_OBJECT_LAYER_START_CODE_MAX => {
                let layer_id = (code - VIDEO_OBJECT_LAYER_START_CODE_MIN) as u8;
                if self
                    .layer
                    .is_some_and(|id| id != (self.video_object_id, layer_id))
                {
                    return Err(StreamDecodeError::InvalidPicture);
                }
                self.layer = Some((self.video_object_id, layer_id));
                let vol = parse_video_object_layer(unit, self.profile_level)?;
                if vol.width == 0
                    || vol.height == 0
                    || u32::from(vol.width) * u32::from(vol.height) > 4096 * 2160
                    || vol.scalability
                    || vol.sprite_geometry.is_some_and(|g| {
                        g.width == 0
                            || g.height == 0
                            || u32::from(g.width) * u32::from(g.height) > 4096 * 2160
                    })
                    || vol.video_object_layer_shape != 0
                {
                    return Err(StreamDecodeError::InvalidPicture);
                }
                if self.vol != Some(vol) {
                    self.sprite = None;
                }
                self.vol = Some(vol);
            }
            GROUP_OF_VOP_START_CODE => {
                let gov = parse_group_of_vop_header(unit)?;
                let secs = u64::from(gov.time_code.hours) * 3600
                    + u64::from(gov.time_code.minutes) * 60
                    + u64::from(gov.time_code.seconds);
                self.sync_sec = secs;
                self.b_base_sec = secs;
            }
            VOP_START_CODE => {
                self.decode_vop_unit(unit, out)?;
            }
            _ => {}
        }
        Ok(())
    }
    fn decode_vop_unit(
        &mut self,
        unit: &[u8],
        out: &mut Vec<DecodedFrame>,
    ) -> Result<(), StreamDecodeError> {
        let vol = self.vol.ok_or(StreamDecodeError::MissingVol)?;
        if vol.bits_per_pixel != 8 {
            return Err(StreamDecodeError::Vol(VolParseError::UnsupportedBranch(
                "expected 8-bit video",
            )));
        }
        let (mb_width, mb_height) = vop_mb_dimensions(&vol);
        let mb_count = mb_width * mb_height;
        let mut br = BitReader::new(unit);
        br.skip_bits(32)
            .map_err(|_| StreamDecodeError::Vop(VopParseError::Truncated))?;
        let vop = parse_vop_header_body(
            &mut br,
            vol.time_increment_resolution,
            VopContext::from_vol(&vol),
        )?;
        let res = i64::from(vol.time_increment_resolution.max(1));
        let is_anchor = !matches!(vop.coding_type, VopCodingType::B);
        let sample_mode = sample_mode_of(&vol);
        if matches!(vol.sprite_enable, SpriteEnable::Static) {
            return self.decode_static_sprite_vop(&vol, &vop, &mut br, res, out);
        }
        if !vop.coded {
            return self.decode_uncoded_vop(&vop, mb_count, mb_width, mb_height, res, out);
        }
        self.sequence.set_reference_override(None);
        if let Some(newpred) = vol.newpred {
            if !newpred.segment_is_vop {
                return Err(StreamDecodeError::Vop(VopParseError::UnsupportedBranch(
                    "newpred_segment_type == Video Packet (per-packet reference selection, \
                     subclause 7.14.1)",
                )));
            }
            if let Some(id) = vop.vop_id_for_prediction {
                match vop.coding_type {
                    VopCodingType::I => {}
                    VopCodingType::P | VopCodingType::S => {
                        let reference = self
                            .newpred_memory
                            .iter()
                            .rev()
                            .find(|(held, _)| *held == id)
                            .map(|(_, frame)| frame.clone())
                            .ok_or(StreamDecodeError::MissingNewpredReference { vop_id: id })?;
                        self.sequence.set_reference_override(Some(reference));
                    }
                    VopCodingType::B => {
                        return Err(StreamDecodeError::Vop(VopParseError::UnsupportedBranch(
                            "vop_id_for_prediction on a B-VOP",
                        )));
                    }
                }
            }
        }
        match vop.coding_type {
            VopCodingType::I => {
                let mbs = if vol.data_partitioned {
                    crate::media::video_coding::mpeg4::vop_decode::decode_i_vop_macroblocks_dp(
                        &mut br, &vol, &vop,
                    )?
                } else {
                    decode_i_vop_macroblocks(&mut br, &vol, &vop)?
                };
                out.extend(self.sequence.push_i_vop_depth(
                    mb_width,
                    mb_height,
                    &mbs,
                    u32::from(vol.bits_per_pixel),
                )?);
                self.anchor_motion = None;
            }
            VopCodingType::P => {
                if self.sequence.store().p_vop_reference().is_none() {
                    return Err(StreamDecodeError::MissingAnchor);
                }
                let entries = if vol.data_partitioned {
                    crate::media::video_coding::mpeg4::vop_decode::decode_p_vop_macroblocks_dp(
                        &mut br, &vol, &vop,
                    )?
                } else {
                    decode_p_vop_macroblocks(&mut br, &vol, &vop)?
                };
                self.anchor_motion = Some(motion_of_p_entries(&entries));
                out.extend(if vol.obmc_disable {
                    self.sequence.push_p_vop(
                        mb_width,
                        mb_height,
                        &entries,
                        vop.rounding_type,
                        sample_mode,
                        u32::from(vol.bits_per_pixel),
                    )?
                } else {
                    self.sequence.push_p_vop_obmc(
                        mb_width,
                        mb_height,
                        &entries,
                        vop.rounding_type,
                        u32::from(vol.bits_per_pixel),
                    )?
                });
            }
            VopCodingType::S => {
                if self.sequence.store().p_vop_reference().is_none() {
                    return Err(StreamDecodeError::MissingAnchor);
                }
                let (entries, geometry) = if vol.data_partitioned {
                    crate::media::video_coding::mpeg4::vop_decode::decode_s_gmc_vop_macroblocks_dp(
                        &mut br, &vol, &vop,
                    )?
                } else {
                    decode_s_gmc_vop_macroblocks(&mut br, &vol, &vop)?
                };
                self.anchor_motion = Some(motion_of_s_entries(&entries));
                out.extend(self.sequence.push_s_gmc_vop(
                    mb_width,
                    mb_height,
                    &entries,
                    &geometry,
                    vop.rounding_type,
                    sample_mode,
                    u32::from(vol.bits_per_pixel),
                )?);
            }
            VopCodingType::B => {
                let (trb, trd) = self.b_vop_temporal_refs(&vop, res)?;
                if vol.interlaced {
                    let entries = decode_b_vop_interlaced_macroblocks(
                        &mut br,
                        &vol,
                        &vop,
                        trb,
                        trd,
                        self.anchor_motion.as_deref(),
                    )?;
                    let field_mode = if vol.quarter_sample {
                        crate::media::video_coding::mpeg4::bvop_field_motion::FieldSampleMode::QuarterSample {
                            bits_per_pixel: u32::from(vol.bits_per_pixel),
                        }
                    } else {
                        crate::media::video_coding::mpeg4::bvop_field_motion::FieldSampleMode::HalfSample
                    };
                    out.extend(self.sequence.push_b_vop_interlaced(
                        mb_width,
                        mb_height,
                        &entries,
                        vop.rounding_type,
                        sample_mode,
                        field_mode,
                        u32::from(vol.bits_per_pixel),
                    )?);
                } else {
                    let progressive: Vec<PvopMbMotion> = self
                        .anchor_motion
                        .as_deref()
                        .map(|m| m.iter().map(|a| a.progressive()).collect())
                        .unwrap_or_default();
                    let entries = decode_b_vop_macroblocks(
                        &mut br,
                        &vol,
                        &vop,
                        trb,
                        trd,
                        self.anchor_motion.as_deref().map(|_| &progressive[..]),
                    )?;
                    out.extend(self.sequence.push_b_vop(
                        mb_width,
                        mb_height,
                        &entries,
                        vop.rounding_type,
                        sample_mode,
                        u32::from(vol.bits_per_pixel),
                    )?);
                }
            }
        }
        if is_anchor {
            self.advance_anchor_time(&vop, res);
            if let Some(id) = vop.vop_id {
                if matches!(vop.coding_type, VopCodingType::I) {
                    self.newpred_memory.clear();
                }
                if let Some(frame) = self.sequence.store().backward() {
                    if self.newpred_memory.len() == NEWPRED_MEMORY_VOPS {
                        self.newpred_memory.pop_front();
                    }
                    self.newpred_memory.push_back((id, frame.clone()));
                }
            }
        }
        Ok(())
    }
    fn decode_static_sprite_vop(
        &mut self,
        vol: &VolHeader,
        vop: &VopHeader,
        br: &mut BitReader<'_>,
        res: i64,
        out: &mut Vec<DecodedFrame>,
    ) -> Result<(), StreamDecodeError> {
        let unsupported = |what| StreamDecodeError::Vop(VopParseError::UnsupportedBranch(what));
        if vol.low_latency_sprite_enable.unwrap_or(false) {
            return Err(unsupported("low_latency_sprite_enable"));
        }
        if vol.bits_per_pixel != 8 {
            return Err(unsupported("static sprite with bits_per_pixel != 8"));
        }
        let geometry = vol
            .sprite_geometry
            .ok_or_else(|| unsupported("static sprite without geometry"))?;
        match vop.coding_type {
            VopCodingType::I => {
                if !vop.coded {
                    return Err(unsupported("static sprite I-VOP with vop_coded == 0"));
                }
                let sprite_vol = VolHeader {
                    width: geometry.width,
                    height: geometry.height,
                    ..*vol
                };
                let (mb_width, mb_height) = vop_mb_dimensions(&sprite_vol);
                let mbs = if vol.data_partitioned {
                    crate::media::video_coding::mpeg4::vop_decode::decode_i_vop_macroblocks_dp(
                        br,
                        &sprite_vol,
                        vop,
                    )?
                } else {
                    decode_i_vop_macroblocks(br, &sprite_vol, vop)?
                };
                let mut frame = DecodedFrame::new(mb_width * 16, mb_height * 16, VopCodingType::I)
                    .map_err(FrameDecodeError::from)?;
                for (idx, mb) in mbs.iter().enumerate() {
                    frame
                        .blit_macroblock(idx % mb_width, idx / mb_width, mb)
                        .map_err(FrameDecodeError::from)?;
                }
                self.sprite = Some(
                    crate::media::video_coding::mpeg4::static_sprite::SpritePlanes::from_aligned(
                        frame.luma_samples(),
                        frame.cb_samples(),
                        frame.cr_samples(),
                        mb_width * 16,
                        usize::from(geometry.width),
                        usize::from(geometry.height),
                        i64::from(geometry.left),
                        i64::from(geometry.top),
                    )
                    .ok_or_else(|| unsupported("static sprite geometry"))?,
                );
                self.anchor_motion = None;
                self.advance_anchor_time(vop, res);
                Ok(())
            }
            VopCodingType::S => {
                let sprite = self
                    .sprite
                    .as_ref()
                    .ok_or(StreamDecodeError::MissingAnchor)?;
                if vol.width == 0 || vol.height == 0 {
                    return Err(unsupported("static sprite VOP of zero size"));
                }
                let (mb_width, mb_height) = vop_mb_dimensions(vol);
                let (fw, fh) = (mb_width * 16, mb_height * 16);
                let accuracy = vol
                    .sprite_warping_accuracy
                    .ok_or_else(|| unsupported("static sprite without warping accuracy"))?;
                let bpp = u32::from(vol.bits_per_pixel);
                let block = vop.static_sprite.unwrap_or(
                    crate::media::video_coding::mpeg4::vop::StaticSpriteVop {
                        warping_points: 0,
                        trajectory: [[0; 2]; 4],
                        brightness_change: None,
                    },
                );
                let (luma, cb, cr) =
                    crate::media::video_coding::mpeg4::static_sprite::warp_static_sprite_vop(
                        sprite,
                        u32::from(vol.width),
                        u32::from(vol.height),
                        fw,
                        fh,
                        accuracy,
                        bpp,
                        block.warping_points,
                        &block.trajectory,
                        block.brightness_change,
                    )
                    .ok_or_else(|| unsupported("static sprite warp"))?;
                let frame = DecodedFrame::from_planes(fw, fh, VopCodingType::S, luma, cb, cr)
                    .map_err(FrameDecodeError::from)?;
                out.extend(self.sequence.push_reconstructed_anchor(frame));
                self.anchor_motion = None;

                self.advance_anchor_time(vop, res);
                Ok(())
            }
            _ => Err(unsupported("P/B-VOP in a static sprite VOL")),
        }
    }

    fn decode_uncoded_vop(
        &mut self,
        vop: &VopHeader,
        mb_count: usize,
        mb_width: usize,
        mb_height: usize,
        res: i64,
        out: &mut Vec<DecodedFrame>,
    ) -> Result<(), StreamDecodeError> {
        if self.sequence.store().p_vop_reference().is_none() {
            return Err(StreamDecodeError::MissingAnchor);
        }
        let vol = self.vol.as_ref().expect("vol checked by caller");
        let bpp = u32::from(vol.bits_per_pixel);
        match vop.coding_type {
            VopCodingType::B => {
                let entries: Vec<_> = (0..mb_count).map(|_| forward_copy_b_mb()).collect();
                out.extend(self.sequence.push_b_vop(
                    mb_width,
                    mb_height,
                    &entries,
                    0,
                    BVopSampleMode::HalfPel,
                    bpp,
                )?);
            }
            _ => {
                let entries: Vec<_> = (0..mb_count)
                    .map(|_| PVopMbContent::Inter {
                        motion: PvopMbMotion::Skipped,
                        residual: InterMacroblock::zero(),
                    })
                    .collect();
                self.anchor_motion =
                    Some(vec![AnchorMbMotion::Frame(PvopMbMotion::Skipped); mb_count]);
                let sample_mode = sample_mode_of(vol);
                out.extend(self.sequence.push_p_vop(
                    mb_width,
                    mb_height,
                    &entries,
                    0,
                    sample_mode,
                    bpp,
                )?);

                self.advance_anchor_time(vop, res);
            }
        }
        Ok(())
    }
    fn advance_anchor_time(&mut self, vop: &VopHeader, res: i64) {
        self.b_base_sec = self.sync_sec;
        self.sync_sec += u64::from(vop.modulo_time_base);
        let ticks = self.sync_sec as i64 * res + i64::from(vop.time_increment);
        self.prev_anchor_ticks = self.last_anchor_ticks;
        self.last_anchor_ticks = Some(ticks);
    }
    fn b_vop_temporal_refs(
        &self,
        vop: &VopHeader,
        res: i64,
    ) -> Result<(i32, i32), StreamDecodeError> {
        let (Some(prev), Some(last)) = (self.prev_anchor_ticks, self.last_anchor_ticks) else {
            return Err(StreamDecodeError::MissingAnchor);
        };
        let b_ticks = (self.b_base_sec + u64::from(vop.modulo_time_base)) as i64 * res
            + i64::from(vop.time_increment);
        let trd = last - prev;
        let trb = b_ticks - prev;
        if trd <= 0 || trb <= 0 || trb >= trd {
            return Err(StreamDecodeError::BadTemporalReference { trb, trd });
        }
        Ok((trb as i32, trd as i32))
    }
}
fn sample_mode_of(vol: &VolHeader) -> BVopSampleMode {
    if vol.quarter_sample {
        BVopSampleMode::QuarterPel {
            bits_per_pixel: u32::from(vol.bits_per_pixel),
        }
    } else {
        BVopSampleMode::HalfPel
    }
}
fn motion_of_p_entries(entries: &[PVopMbContent]) -> Vec<AnchorMbMotion> {
    entries
        .iter()
        .map(|e| match e {
            PVopMbContent::Inter { motion, .. } => AnchorMbMotion::Frame(*motion),
            PVopMbContent::FieldInter {
                mvs,
                top_field_ref,
                bottom_field_ref,
                ..
            } => AnchorMbMotion::Field {
                mvs: *mvs,
                top_ref: *top_field_ref,
                bottom_ref: *bottom_field_ref,
            },
            PVopMbContent::Intra(_) => AnchorMbMotion::Frame(PvopMbMotion::Intra),
        })
        .collect()
}
fn motion_of_s_entries(entries: &[SGmcMbContent]) -> Vec<AnchorMbMotion> {
    entries
        .iter()
        .map(|e| match e {
            SGmcMbContent::Local { motion, .. } => AnchorMbMotion::Frame(*motion),
            SGmcMbContent::FieldLocal {
                mvs,
                top_field_ref,
                bottom_field_ref,
                ..
            } => AnchorMbMotion::Field {
                mvs: *mvs,
                top_ref: *top_field_ref,
                bottom_ref: *bottom_field_ref,
            },
            SGmcMbContent::Gmc { amv, .. } => AnchorMbMotion::Frame(PvopMbMotion::OneMv(*amv)),
            SGmcMbContent::Intra(_) => AnchorMbMotion::Frame(PvopMbMotion::Intra),
        })
        .collect()
}
fn forward_copy_b_mb() -> crate::media::video_coding::mpeg4::bvop_mv::BVopMbTexturedDecode {
    use crate::media::video_coding::mpeg4::bvop::BVopMbType;
    use crate::media::video_coding::mpeg4::bvop_mv::{BVopMbDecode, BVopMbTexturedDecode};
    use crate::media::video_coding::mpeg4::bvop_prediction::{BVopMvPair, BVopPredictionMode};
    use crate::media::video_coding::mpeg4::motion::MotionVector;
    let zero = MotionVector { x: 0, y: 0 };
    BVopMbTexturedDecode {
        motion: BVopMbDecode {
            mb_type: BVopMbType::Forward,
            prediction_mode: BVopPredictionMode::ForwardOnly,
            cbpb: None,
            dbquant_delta: None,
            mvs: [BVopMvPair {
                forward: zero,
                backward: zero,
            }; 4],
            forward_chroma_mv: zero,
            backward_chroma_mv: zero,
        },
        residual: InterMacroblock::zero(),
    }
}
fn scan_start_codes(data: &[u8]) -> Vec<usize> {
    let mut out = Vec::new();
    let mut i = 0usize;
    while i + 3 < data.len() {
        if data[i] == 0 && data[i + 1] == 0 && data[i + 2] == 1 {
            out.push(i);
            if out.len() > 64 {
                break;
            }
            // The next start code cannot overlap the 4-byte header.
            i += 4;
        } else if data[i + 2] > 1 {
            // Skip past a byte that can't begin a prefix.
            i += 3;
        } else if data[i + 1] != 0 {
            i += 2;
        } else {
            i += 1;
        }
    }
    out
}
