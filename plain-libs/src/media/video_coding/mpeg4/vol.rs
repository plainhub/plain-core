// Adapted from oxideav-mpeg4video 0.1.12 for decoding (see SOURCE.json).
use crate::media::video_coding::mpeg4::bitreader::{BitReader, BitReaderError};

pub const VISUAL_OBJECT_SEQUENCE_START_CODE: u32 = 0x0000_01B0;

pub const VISUAL_OBJECT_SEQUENCE_END_CODE: u32 = 0x0000_01B1;

pub const VISUAL_OBJECT_START_CODE: u32 = 0x0000_01B5;

pub const VIDEO_OBJECT_LAYER_START_CODE_MIN: u32 = 0x0000_0120;

pub const VIDEO_OBJECT_LAYER_START_CODE_MAX: u32 = 0x0000_012F;

pub const VIDEO_OBJECT_START_CODE_MIN: u32 = 0x0000_0100;

pub const VIDEO_OBJECT_START_CODE_MAX: u32 = 0x0000_011F;
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum VolParseError {
    Truncated,
    MissingStartCode { expected: &'static str, found: u32 },
    UnsupportedProfile(u8),
    UnsupportedFgs,
    MarkerBitMissing,
    ForbiddenAspectRatio,
    UnsupportedShape(u8),
    UnsupportedVisualObjectType(u8),
    BadQuantPrecision(u8),
    UnsupportedBranch(&'static str),
    EmptyQuantMatrix(&'static str),
    ReservedWarpingPoints(u8),
}
impl core::fmt::Display for VolParseError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            VolParseError::Truncated => write!(f, "VOL header truncated"),
            VolParseError::MissingStartCode { expected, found } => {
                write!(f, "missing {expected} start code (found 0x{found:08X})")
            }
            VolParseError::UnsupportedProfile(p) => {
                write!(f, "unsupported profile_and_level_indication 0x{p:02X}")
            }
            VolParseError::UnsupportedFgs => {
                write!(f, "Fine-Granularity-Scalable VOL header path not supported")
            }
            VolParseError::MarkerBitMissing => write!(f, "marker_bit was 0 (expected 1)"),
            VolParseError::ForbiddenAspectRatio => {
                write!(f, "aspect_ratio_info=0000 is forbidden (Table 6-14)")
            }
            VolParseError::UnsupportedShape(s) => {
                write!(f, "video_object_layer_shape={s} not yet supported")
            }
            VolParseError::UnsupportedVisualObjectType(t) => {
                write!(f, "visual_object_type={t} not supported by this parser")
            }
            VolParseError::BadQuantPrecision(p) => {
                write!(f, "quant_precision={p} outside the allowed 3..=9 range")
            }
            VolParseError::UnsupportedBranch(name) => {
                write!(f, "VOL branch '{name}' not supported by round-3 parser")
            }
            VolParseError::EmptyQuantMatrix(name) => {
                write!(
                    f,
                    "{name}_quant_mat first value was 0 (list must hold 2..=64 entries)"
                )
            }
            VolParseError::ReservedWarpingPoints(n) => {
                write!(
                    f,
                    "no_of_sprite_warping_points={n} is in the reserved 5..=63 range (Table 6-20)"
                )
            }
        }
    }
}
impl std::error::Error for VolParseError {}
impl From<BitReaderError> for VolParseError {
    fn from(_: BitReaderError) -> Self {
        VolParseError::Truncated
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SpriteEnable {
    NotUsed,
    Static,
    Gmc,
    Reserved,
}
impl SpriteEnable {
    fn from_one_bit(bit: u32) -> Self {
        if bit & 1 == 1 {
            SpriteEnable::Static
        } else {
            SpriteEnable::NotUsed
        }
    }
    fn from_two_bits(bits: u32) -> Self {
        match bits & 0b11 {
            0b00 => SpriteEnable::NotUsed,
            0b01 => SpriteEnable::Static,
            0b10 => SpriteEnable::Gmc,
            0b11 => SpriteEnable::Reserved,
            _ => unreachable!("masked to 2 bits"),
        }
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SpriteWarpingAccuracy {
    HalfPel,
    QuarterPel,
    EighthPel,
    SixteenthPel,
}
impl SpriteWarpingAccuracy {
    fn from_bits(bits: u32) -> Self {
        match bits & 0b11 {
            0b00 => SpriteWarpingAccuracy::HalfPel,
            0b01 => SpriteWarpingAccuracy::QuarterPel,
            0b10 => SpriteWarpingAccuracy::EighthPel,
            0b11 => SpriteWarpingAccuracy::SixteenthPel,
            _ => unreachable!("masked to 2 bits"),
        }
    }
    pub const fn s(self) -> i64 {
        match self {
            SpriteWarpingAccuracy::HalfPel => 2,
            SpriteWarpingAccuracy::QuarterPel => 4,
            SpriteWarpingAccuracy::EighthPel => 8,
            SpriteWarpingAccuracy::SixteenthPel => 16,
        }
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SpriteGeometry {
    pub width: u16,
    pub height: u16,
    pub left: i16,
    pub top: i16,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]

pub struct ColourDescription {
    pub colour_primaries: u8,
    pub transfer_characteristics: u8,
    pub matrix_coefficients: u8,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]

pub struct VideoSignalType {
    pub video_format: u8,
    pub video_range: bool,
    pub colour: Option<ColourDescription>,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]

pub struct VisualObjectHeader {
    pub visual_object_verid: u8,
    pub visual_object_priority: u8,
    pub is_visual_object_identifier: bool,
    pub visual_object_type: u8,
    pub video_signal_type: Option<VideoSignalType>,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AspectRatio {
    Square,
    Par12x11,
    Par10x11,
    Par16x11,
    Par40x33,
    Extended { par_width: u8, par_height: u8 },
    Reserved(u8),
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VolControlParameters {
    pub chroma_format: u8,
    pub low_delay: bool,
    pub vbv: Option<VbvParameters>,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VbvParameters {
    pub bit_rate: u32,
    pub vbv_buffer_size: u32,
    pub vbv_occupancy: u32,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[non_exhaustive]
pub struct ComplexityEstimation {
    pub estimation_method: u8,
    pub opaque: bool,
    pub transparent: bool,
    pub intra_cae: bool,
    pub inter_cae: bool,
    pub no_update: bool,
    pub upsampling: bool,
    pub intra_blocks: bool,
    pub inter_blocks: bool,
    pub inter4v_blocks: bool,
    pub not_coded_blocks: bool,
    pub dct_coefs: bool,
    pub dct_lines: bool,
    pub vlc_symbols: bool,
    pub vlc_bits: bool,
    pub apm: bool,
    pub npm: bool,
    pub interpolate_mc_q: bool,
    pub forw_back_mc_q: bool,
    pub halfpel2: bool,
    pub halfpel4: bool,
    pub sadct: bool,
    pub quarterpel: bool,
}
impl ComplexityEstimation {
    pub fn vop_header_bits(
        &self,
        coding_type: crate::media::video_coding::mpeg4::vop::VopCodingType,
        sprite_static: bool,
    ) -> u32 {
        use crate::media::video_coding::mpeg4::vop::VopCodingType;
        if self.estimation_method > 1 {
            return 0;
        }
        let n = |flags: &[bool]| -> u32 { flags.iter().map(|&f| u32::from(f)).sum() };
        let shape = 8 * n(&[
            self.opaque,
            self.transparent,
            self.intra_cae,
            self.inter_cae,
            self.no_update,
            self.upsampling,
        ]);
        let texture = 8 * n(&[
            self.intra_blocks,
            self.not_coded_blocks,
            self.dct_coefs,
            self.dct_lines,
            self.vlc_symbols,
        ]) + 4 * u32::from(self.vlc_bits);
        let inter = 8 * n(&[
            self.inter_blocks,
            self.inter4v_blocks,
            self.apm,
            self.npm,
            self.forw_back_mc_q,
            self.halfpel2,
            self.halfpel4,
        ]);
        let version2 = 8 * n(&[self.sadct, self.quarterpel]);
        let interpolate = 8 * u32::from(self.interpolate_mc_q);
        match coding_type {
            VopCodingType::I => shape + texture + 8 * u32::from(self.sadct),
            VopCodingType::P => shape + texture + inter + version2,
            VopCodingType::B => shape + texture + inter + interpolate + version2,
            VopCodingType::S if sprite_static => texture + inter + interpolate,
            VopCodingType::S => 0,
        }
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub struct NewpredConfig {
    pub requested_upstream_message_type: u8,
    pub segment_is_vop: bool,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub struct VolHeader {
    pub profile_level: u8,
    pub width: u16,
    pub height: u16,
    pub time_increment_resolution: u16,
    pub fixed_vop_rate: bool,
    pub fixed_vop_time_increment: Option<u16>,
    pub aspect_ratio: AspectRatio,
    pub vol_control: Option<VolControlParameters>,
    pub random_accessible_vol: bool,
    pub video_object_type_indication: u8,
    pub is_object_layer_identifier: bool,
    pub video_object_layer_verid: u8,
    pub video_object_layer_priority: u8,
    pub video_object_layer_shape: u8,
    pub interlaced: bool,
    pub obmc_disable: bool,
    pub sprite_enable: SpriteEnable,
    pub no_of_sprite_warping_points: Option<u8>,
    pub sprite_warping_accuracy: Option<SpriteWarpingAccuracy>,
    pub sprite_brightness_change: Option<bool>,
    pub sprite_geometry: Option<SpriteGeometry>,
    pub low_latency_sprite_enable: Option<bool>,
    pub not_8_bit: bool,
    pub quant_precision: u8,
    pub bits_per_pixel: u8,
    pub quant_type: bool,
    pub intra_quant_mat: Option<[u8; 64]>,
    pub nonintra_quant_mat: Option<[u8; 64]>,
    pub quarter_sample: bool,
    pub complexity_estimation_disable: bool,
    pub complexity_estimation: Option<ComplexityEstimation>,
    pub resync_marker_disable: bool,
    pub data_partitioned: bool,
    pub reversible_vlc: bool,
    pub newpred_enable: bool,
    pub newpred: Option<NewpredConfig>,
    pub reduced_resolution_vop_enable: bool,
    pub scalability: bool,
}
fn vop_time_increment_bits(resolution: u16) -> u8 {
    if resolution <= 1 {
        return 1;
    }
    let n = u32::from(resolution);
    32 - (n - 1).leading_zeros() as u8
}
fn parse_aspect_ratio(br: &mut BitReader<'_>, code: u8) -> Result<AspectRatio, VolParseError> {
    Ok(match code {
        0b0000 => return Err(VolParseError::ForbiddenAspectRatio),
        0b0001 => AspectRatio::Square,
        0b0010 => AspectRatio::Par12x11,
        0b0011 => AspectRatio::Par10x11,
        0b0100 => AspectRatio::Par16x11,
        0b0101 => AspectRatio::Par40x33,
        0b1111 => {
            let par_width = br.read_bits(8)? as u8;
            let par_height = br.read_bits(8)? as u8;
            AspectRatio::Extended {
                par_width,
                par_height,
            }
        }
        other => AspectRatio::Reserved(other),
    })
}
fn read_marker_bit(br: &mut BitReader<'_>) -> Result<(), VolParseError> {
    if br.read_bool()? {
        Ok(())
    } else {
        Err(VolParseError::MarkerBitMissing)
    }
}
fn parse_quant_matrix(
    br: &mut BitReader<'_>,
    name: &'static str,
) -> Result<[u8; 64], VolParseError> {
    let mut mat = [0u8; 64];
    let mut last_nonzero: u8 = 0;
    let mut terminated = false;
    for (i, slot) in mat.iter_mut().enumerate() {
        let v = br.read_bits(8)? as u8;
        if v == 0 {
            if i == 0 {
                return Err(VolParseError::EmptyQuantMatrix(name));
            }
            terminated = true;
            break;
        }
        *slot = v;
        last_nonzero = v;
    }
    if terminated {
        for slot in mat.iter_mut() {
            if *slot == 0 {
                *slot = last_nonzero;
            }
        }
    }
    Ok(mat)
}
fn read_simsbf_13(br: &mut BitReader<'_>) -> Result<i16, VolParseError> {
    let raw = br.read_bits(13)? as i16;
    Ok((raw << 3) >> 3)
}
fn parse_vol_control(br: &mut BitReader<'_>) -> Result<VolControlParameters, VolParseError> {
    let chroma_format = br.read_bits(2)? as u8;
    let low_delay = br.read_bool()?;
    let vbv_parameters = br.read_bool()?;
    let vbv = if vbv_parameters {
        let first_half_bit_rate = br.read_bits(15)?;
        read_marker_bit(br)?;
        let latter_half_bit_rate = br.read_bits(15)?;
        read_marker_bit(br)?;
        let first_half_vbv_buffer_size = br.read_bits(15)?;
        read_marker_bit(br)?;
        let latter_half_vbv_buffer_size = br.read_bits(3)?;
        let first_half_vbv_occupancy = br.read_bits(11)?;
        read_marker_bit(br)?;
        let latter_half_vbv_occupancy = br.read_bits(15)?;
        read_marker_bit(br)?;
        Some(VbvParameters {
            bit_rate: (first_half_bit_rate << 15) | latter_half_bit_rate,
            vbv_buffer_size: (first_half_vbv_buffer_size << 3) | latter_half_vbv_buffer_size,
            vbv_occupancy: (first_half_vbv_occupancy << 15) | latter_half_vbv_occupancy,
        })
    } else {
        None
    };
    Ok(VolControlParameters {
        chroma_format,
        low_delay,
        vbv,
    })
}

pub fn parse_video_object_layer(
    data: &[u8],
    profile_level: u8,
) -> Result<VolHeader, VolParseError> {
    let mut br = BitReader::new(data);
    let start = br.read_bits(32)?;
    if !(VIDEO_OBJECT_LAYER_START_CODE_MIN..=VIDEO_OBJECT_LAYER_START_CODE_MAX).contains(&start) {
        return Err(VolParseError::MissingStartCode {
            expected: "video_object_layer_start_code",
            found: start,
        });
    }
    parse_video_object_layer_body(&mut br, profile_level)
}
fn parse_video_object_layer_body(
    br: &mut BitReader<'_>,
    profile_level: u8,
) -> Result<VolHeader, VolParseError> {
    let random_accessible_vol = br.read_bool()?;
    let video_object_type_indication = br.read_bits(8)? as u8;
    let is_object_layer_identifier = br.read_bool()?;
    let (video_object_layer_verid, video_object_layer_priority) = if is_object_layer_identifier {
        (br.read_bits(4)? as u8, br.read_bits(3)? as u8)
    } else {
        (1, 0)
    };
    let aspect_ratio_info = br.read_bits(4)? as u8;
    let aspect_ratio = parse_aspect_ratio(br, aspect_ratio_info)?;
    let vol_control_flag = br.read_bool()?;
    let vol_control = if vol_control_flag {
        Some(parse_vol_control(br)?)
    } else {
        None
    };
    let video_object_layer_shape = br.read_bits(2)? as u8;
    if video_object_layer_shape != 0 {
        return Err(VolParseError::UnsupportedShape(video_object_layer_shape));
    }
    read_marker_bit(br)?;
    let time_increment_resolution = br.read_bits(16)? as u16;
    read_marker_bit(br)?;
    let fixed_vop_rate = br.read_bool()?;
    let fixed_vop_time_increment = if fixed_vop_rate {
        let bits = vop_time_increment_bits(time_increment_resolution) as usize;
        Some(br.read_bits(bits)? as u16)
    } else {
        None
    };
    read_marker_bit(br)?;
    let width = br.read_bits(13)? as u16;
    read_marker_bit(br)?;
    let height = br.read_bits(13)? as u16;
    read_marker_bit(br)?;
    let interlaced = br.read_bool()?;
    let obmc_disable = br.read_bool()?;
    let sprite_enable = if video_object_layer_verid == 1 {
        SpriteEnable::from_one_bit(br.read_bits(1)?)
    } else {
        SpriteEnable::from_two_bits(br.read_bits(2)?)
    };
    let (
        no_of_sprite_warping_points,
        sprite_warping_accuracy,
        sprite_brightness_change,
        sprite_geometry,
        low_latency_sprite_enable,
    ) = match sprite_enable {
        SpriteEnable::Gmc => {
            let points = br.read_bits(6)? as u8;
            if points == 4 {
                return Err(VolParseError::UnsupportedBranch(
                    "GMC perspective (4 warping points)",
                ));
            }
            if points > 4 {
                return Err(VolParseError::ReservedWarpingPoints(points));
            }
            let accuracy = SpriteWarpingAccuracy::from_bits(br.read_bits(2)?);
            let brightness = br.read_bool()?;
            if brightness {
                return Err(VolParseError::UnsupportedBranch(
                    "GMC sprite_brightness_change == 1",
                ));
            }
            (Some(points), Some(accuracy), Some(brightness), None, None)
        }
        SpriteEnable::Static => {
            let width = br.read_bits(13)? as u16;
            read_marker_bit(br)?;
            let height = br.read_bits(13)? as u16;
            read_marker_bit(br)?;
            let left = read_simsbf_13(br)?;
            read_marker_bit(br)?;
            let top = read_simsbf_13(br)?;
            read_marker_bit(br)?;
            let points = br.read_bits(6)? as u8;
            if points > 4 {
                return Err(VolParseError::ReservedWarpingPoints(points));
            }
            let accuracy = SpriteWarpingAccuracy::from_bits(br.read_bits(2)?);
            let brightness = br.read_bool()?;
            let low_latency = br.read_bool()?;
            let geometry = SpriteGeometry {
                width,
                height,
                left,
                top,
            };
            (
                Some(points),
                Some(accuracy),
                Some(brightness),
                Some(geometry),
                Some(low_latency),
            )
        }
        SpriteEnable::Reserved => {
            return Err(VolParseError::UnsupportedBranch("sprite_enable reserved"));
        }
        SpriteEnable::NotUsed => (None, None, None, None, None),
    };
    let not_8_bit = br.read_bool()?;
    let (quant_precision, bits_per_pixel) = if not_8_bit {
        let qp = br.read_bits(4)? as u8;
        let bpp = br.read_bits(4)? as u8;
        if !(3..=9).contains(&qp) {
            return Err(VolParseError::BadQuantPrecision(qp));
        }
        (qp, bpp)
    } else {
        (5, 8)
    };
    let quant_type = br.read_bool()?;
    let (intra_quant_mat, nonintra_quant_mat) = if quant_type {
        let load_intra = br.read_bool()?;
        let intra = if load_intra {
            Some(parse_quant_matrix(br, "intra")?)
        } else {
            None
        };
        let load_nonintra = br.read_bool()?;
        let nonintra = if load_nonintra {
            Some(parse_quant_matrix(br, "nonintra")?)
        } else {
            None
        };
        (intra, nonintra)
    } else {
        (None, None)
    };
    let quarter_sample = if video_object_layer_verid != 1 {
        br.read_bool()?
    } else {
        false
    };
    let complexity_estimation_disable = br.read_bool()?;
    let complexity_estimation = if complexity_estimation_disable {
        None
    } else {
        Some(parse_complexity_estimation(br)?)
    };
    let resync_marker_disable = br.read_bool()?;
    let data_partitioned = br.read_bool()?;
    let reversible_vlc = if data_partitioned {
        br.read_bool()?
    } else {
        false
    };
    let (newpred, reduced_resolution_vop_enable) = if video_object_layer_verid != 1 {
        let newpred = if br.read_bool()? {
            let requested_upstream_message_type = br.read_bits(2)? as u8;
            let segment_is_vop = br.read_bool()?;
            Some(NewpredConfig {
                requested_upstream_message_type,
                segment_is_vop,
            })
        } else {
            None
        };
        let rr = br.read_bool()?;
        (newpred, rr)
    } else {
        (None, false)
    };
    let newpred_enable = newpred.is_some();
    let scalability = br.read_bool()?;
    Ok(VolHeader {
        profile_level,
        width,
        height,
        time_increment_resolution,
        fixed_vop_rate,
        fixed_vop_time_increment,
        aspect_ratio,
        vol_control,
        random_accessible_vol,
        video_object_type_indication,
        is_object_layer_identifier,
        video_object_layer_verid,
        video_object_layer_priority,
        video_object_layer_shape,
        interlaced,
        obmc_disable,
        sprite_enable,
        no_of_sprite_warping_points,
        sprite_warping_accuracy,
        sprite_brightness_change,
        sprite_geometry,
        low_latency_sprite_enable,
        not_8_bit,
        quant_precision,
        bits_per_pixel,
        quant_type,
        intra_quant_mat,
        nonintra_quant_mat,
        quarter_sample,
        complexity_estimation_disable,
        complexity_estimation,
        resync_marker_disable,
        data_partitioned,
        reversible_vlc,
        newpred_enable,
        newpred,
        reduced_resolution_vop_enable,
        scalability,
    })
}
fn parse_complexity_estimation(
    br: &mut BitReader<'_>,
) -> Result<ComplexityEstimation, VolParseError> {
    let mut ce = ComplexityEstimation {
        estimation_method: br.read_bits(2)? as u8,
        ..ComplexityEstimation::default()
    };
    if ce.estimation_method > 1 {
        return Ok(ce);
    }
    let shape_complexity_estimation_disable = br.read_bool()?;
    if !shape_complexity_estimation_disable {
        ce.opaque = br.read_bool()?;
        ce.transparent = br.read_bool()?;
        ce.intra_cae = br.read_bool()?;
        ce.inter_cae = br.read_bool()?;
        ce.no_update = br.read_bool()?;
        ce.upsampling = br.read_bool()?;
    }
    let texture_complexity_estimation_set_1_disable = br.read_bool()?;
    if !texture_complexity_estimation_set_1_disable {
        ce.intra_blocks = br.read_bool()?;
        ce.inter_blocks = br.read_bool()?;
        ce.inter4v_blocks = br.read_bool()?;
        ce.not_coded_blocks = br.read_bool()?;
    }
    read_marker_bit(br)?;
    let texture_complexity_estimation_set_2_disable = br.read_bool()?;
    if !texture_complexity_estimation_set_2_disable {
        ce.dct_coefs = br.read_bool()?;
        ce.dct_lines = br.read_bool()?;
        ce.vlc_symbols = br.read_bool()?;
        ce.vlc_bits = br.read_bool()?;
    }
    let motion_compensation_complexity_disable = br.read_bool()?;
    if !motion_compensation_complexity_disable {
        ce.apm = br.read_bool()?;
        ce.npm = br.read_bool()?;
        ce.interpolate_mc_q = br.read_bool()?;
        ce.forw_back_mc_q = br.read_bool()?;
        ce.halfpel2 = br.read_bool()?;
        ce.halfpel4 = br.read_bool()?;
    }
    read_marker_bit(br)?;
    if ce.estimation_method == 1 {
        let version2_complexity_estimation_disable = br.read_bool()?;
        if !version2_complexity_estimation_disable {
            ce.sadct = br.read_bool()?;
            ce.quarterpel = br.read_bool()?;
        }
    }
    Ok(ce)
}

pub fn parse_visual_object_sequence_header(data: &[u8]) -> Result<u8, VolParseError> {
    let mut br = BitReader::new(data);
    let sc = br.read_bits(32)?;
    if sc != VISUAL_OBJECT_SEQUENCE_START_CODE {
        return Err(VolParseError::MissingStartCode {
            expected: "visual_object_sequence_start_code",
            found: sc,
        });
    }
    let profile_level = br.read_bits(8)? as u8;
    if (0xE1..=0xE8).contains(&profile_level) {
        return Err(VolParseError::UnsupportedProfile(profile_level));
    }
    Ok(profile_level)
}
fn parse_video_signal_type(
    br: &mut BitReader<'_>,
) -> Result<Option<VideoSignalType>, VolParseError> {
    let present = br.read_bool()?;
    if !present {
        return Ok(None);
    }
    let video_format = br.read_bits(3)? as u8;
    let video_range = br.read_bool()?;
    let has_colour = br.read_bool()?;
    let colour = if has_colour {
        let colour_primaries = br.read_bits(8)? as u8;
        let transfer_characteristics = br.read_bits(8)? as u8;
        let matrix_coefficients = br.read_bits(8)? as u8;
        Some(ColourDescription {
            colour_primaries,
            transfer_characteristics,
            matrix_coefficients,
        })
    } else {
        None
    };
    Ok(Some(VideoSignalType {
        video_format,
        video_range,
        colour,
    }))
}

pub fn parse_visual_object_header(data: &[u8]) -> Result<VisualObjectHeader, VolParseError> {
    let mut br = BitReader::new(data);
    let sc = br.read_bits(32)?;
    if sc != VISUAL_OBJECT_START_CODE {
        return Err(VolParseError::MissingStartCode {
            expected: "visual_object_start_code",
            found: sc,
        });
    }
    let is_visual_object_identifier = br.read_bool()?;
    let (visual_object_verid, visual_object_priority) = if is_visual_object_identifier {
        let verid = br.read_bits(4)? as u8;
        let priority = br.read_bits(3)? as u8;
        (verid, priority)
    } else {
        (1, 1)
    };
    let visual_object_type = br.read_bits(4)? as u8;
    if visual_object_type != 1 {
        return Err(VolParseError::UnsupportedVisualObjectType(
            visual_object_type,
        ));
    }
    let video_signal_type = parse_video_signal_type(&mut br)?;
    Ok(VisualObjectHeader {
        visual_object_verid,
        visual_object_priority,
        is_visual_object_identifier,
        visual_object_type,
        video_signal_type,
    })
}
