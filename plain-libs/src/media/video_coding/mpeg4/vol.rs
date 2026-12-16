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
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[non_exhaustive]
pub struct ComplexityEstimation {
    intra: u32,
    predicted: u32,
    bidirectional: u32,
    sprite: u32,
}
impl ComplexityEstimation {
    pub fn vop_header_bits(
        self,
        coding_type: super::vop::VopCodingType,
        sprite_static: bool,
    ) -> u32 {
        use super::vop::VopCodingType;
        match coding_type {
            VopCodingType::I => self.intra,
            VopCodingType::P => self.predicted,
            VopCodingType::B => self.bidirectional,
            VopCodingType::S if sprite_static => self.sprite,
            VopCodingType::S => 0,
        }
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub struct NewpredConfig {
    pub segment_is_vop: bool,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub struct VolHeader {
    pub width: u16,
    pub height: u16,
    pub time_increment_resolution: u16,
    pub chroma_format: Option<u8>,
    pub interlaced: bool,
    pub obmc_disable: bool,
    pub sprite_enable: SpriteEnable,
    pub no_of_sprite_warping_points: Option<u8>,
    pub sprite_warping_accuracy: Option<SpriteWarpingAccuracy>,
    pub sprite_brightness_change: Option<bool>,
    pub sprite_geometry: Option<SpriteGeometry>,
    pub low_latency_sprite_enable: Option<bool>,
    pub quant_precision: u8,
    pub bits_per_pixel: u8,
    pub quant_type: bool,
    pub intra_quant_mat: Option<[u8; 64]>,
    pub nonintra_quant_mat: Option<[u8; 64]>,
    pub quarter_sample: bool,
    pub complexity_estimation: Option<ComplexityEstimation>,
    pub resync_marker_disable: bool,
    pub data_partitioned: bool,
    pub reversible_vlc: bool,
    pub newpred: Option<NewpredConfig>,
    pub reduced_resolution_vop_enable: bool,
    pub scalability: bool,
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
pub fn parse_video_object_layer(data: &[u8]) -> Result<VolHeader, VolParseError> {
    let mut br = BitReader::new(data);
    let start = br.read_bits(32)?;
    if !(VIDEO_OBJECT_LAYER_START_CODE_MIN..=VIDEO_OBJECT_LAYER_START_CODE_MAX).contains(&start) {
        return Err(VolParseError::MissingStartCode {
            expected: "video_object_layer_start_code",
            found: start,
        });
    }
    parse_video_object_layer_body(&mut br)
}
fn parse_video_object_layer_body(br: &mut BitReader<'_>) -> Result<VolHeader, VolParseError> {
    br.skip_bits(9)?; // random_accessible_vol and video_object_type_indication
    let video_object_layer_verid = if br.read_bool()? {
        let verid = br.read_bits(4)? as u8;
        br.skip_bits(3)?;
        verid
    } else {
        1
    };
    match br.read_bits(4)? {
        0 => return Err(VolParseError::ForbiddenAspectRatio),
        15 => br.skip_bits(16)?,
        _ => {}
    }
    let chroma_format = if br.read_bool()? {
        let format = br.read_bits(2)? as u8;
        br.skip_bits(1)?; // low_delay
        if br.read_bool()? {
            // VBV bit rate, buffer size and occupancy separated by marker bits.
            for len in [15, 15, 15, 14, 15] {
                br.skip_bits(len)?;
                read_marker_bit(br)?;
            }
        }
        Some(format)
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
    if br.read_bool()? {
        br.skip_bits(super::vop::vop_time_increment_bits(time_increment_resolution) as usize)?;
    }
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
            br.skip_bits(2)?;
            let segment_is_vop = br.read_bool()?;
            Some(NewpredConfig { segment_is_vop })
        } else {
            None
        };
        let rr = br.read_bool()?;
        (newpred, rr)
    } else {
        (None, false)
    };

    let scalability = br.read_bool()?;
    Ok(VolHeader {
        width,
        height,
        time_increment_resolution,
        chroma_format,
        interlaced,
        obmc_disable,
        sprite_enable,
        no_of_sprite_warping_points,
        sprite_warping_accuracy,
        sprite_brightness_change,
        sprite_geometry,
        low_latency_sprite_enable,
        quant_precision,
        bits_per_pixel,
        quant_type,
        intra_quant_mat,
        nonintra_quant_mat,
        quarter_sample,
        complexity_estimation,
        resync_marker_disable,
        data_partitioned,
        reversible_vlc,
        newpred,
        reduced_resolution_vop_enable,
        scalability,
    })
}
fn parse_complexity_estimation(
    br: &mut BitReader<'_>,
) -> Result<ComplexityEstimation, VolParseError> {
    let method = br.read_bits(2)?;
    if method > 1 {
        return Ok(ComplexityEstimation::default());
    }
    let mut shape = 0;
    let mut texture = 0;
    let mut inter = 0;
    let mut interpolate = 0;
    if !br.read_bool()? {
        shape = 8 * br.read_bits(6)?.count_ones();
    }
    if !br.read_bool()? {
        texture = 8 * br.read_bits(1)?; // intra_blocks
        inter = 8 * br.read_bits(2)?.count_ones();
        texture += 8 * br.read_bits(1)?; // not_coded_blocks
    }
    read_marker_bit(br)?;
    if !br.read_bool()? {
        texture += 8 * br.read_bits(3)?.count_ones() + 4 * br.read_bits(1)?;
    }
    if !br.read_bool()? {
        inter += 8 * br.read_bits(2)?.count_ones();
        interpolate = 8 * br.read_bits(1)?;
        inter += 8 * br.read_bits(3)?.count_ones();
    }
    read_marker_bit(br)?;
    let (sadct, quarterpel) = if method == 1 && !br.read_bool()? {
        (8 * br.read_bits(1)?, 8 * br.read_bits(1)?)
    } else {
        (0, 0)
    };
    let intra = shape + texture + sadct;
    let predicted = intra + inter + quarterpel;
    Ok(ComplexityEstimation {
        intra,
        predicted,
        bidirectional: predicted + interpolate,
        sprite: texture + inter + interpolate,
    })
}

pub fn parse_visual_object_sequence_header(data: &[u8]) -> Result<(), VolParseError> {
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
    Ok(())
}
pub fn parse_visual_object_header(data: &[u8]) -> Result<(), VolParseError> {
    let mut br = BitReader::new(data);
    let sc = br.read_bits(32)?;
    if sc != VISUAL_OBJECT_START_CODE {
        return Err(VolParseError::MissingStartCode {
            expected: "visual_object_start_code",
            found: sc,
        });
    }
    if br.read_bool()? {
        br.skip_bits(7)?;
    }
    let visual_object_type = br.read_bits(4)? as u8;
    if visual_object_type != 1 {
        return Err(VolParseError::UnsupportedVisualObjectType(
            visual_object_type,
        ));
    }
    if br.read_bool()? {
        br.skip_bits(4)?;
        if br.read_bool()? {
            br.skip_bits(24)?;
        }
    }
    Ok(())
}

#[cfg(test)]
#[path = "../../../../../tests/plain-libs/unit/media/video_coding/mpeg4/vol.rs"]
mod tests;
