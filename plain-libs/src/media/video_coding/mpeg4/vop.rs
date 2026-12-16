// Adapted from oxideav-mpeg4video 0.1.12 for decoding (see SOURCE.json).
use crate::media::video_coding::mpeg4::bitreader::{BitReader, BitReaderError};
use crate::media::video_coding::mpeg4::sprite::{
    SpriteTrajectory, SpriteTrajectoryError, decode_sprite_trajectory,
};
use crate::media::video_coding::mpeg4::vol::{SpriteEnable, VolHeader, VolParseError};

pub const GROUP_OF_VOP_START_CODE: u32 = 0x0000_01B3;

pub const VOP_START_CODE: u32 = 0x0000_01B6;
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VopCodingType {
    I,
    P,
    B,
    S,
}
impl VopCodingType {
    pub fn from_bits(bits: u32) -> Self {
        match bits & 0b11 {
            0b00 => VopCodingType::I,
            0b01 => VopCodingType::P,
            0b10 => VopCodingType::B,
            0b11 => VopCodingType::S,
            _ => unreachable!("masked to 2 bits"),
        }
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]

pub struct TimeCode {
    pub hours: u8,
    pub minutes: u8,
    pub seconds: u8,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]

pub struct GovHeader {
    pub time_code: TimeCode,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]

pub struct VopContext {
    pub quant_precision: u8,
    pub interlaced: bool,
    pub sprite_gmc: bool,
    pub sprite_static: bool,
    pub low_latency_sprite_enable: bool,
    pub no_of_sprite_warping_points: u8,
    pub sprite_brightness_change: bool,
    pub scalability: bool,
    pub newpred_enable: bool,
    pub reduced_resolution_vop_enable: bool,
    pub complexity_estimation: Option<crate::media::video_coding::mpeg4::vol::ComplexityEstimation>,
}
impl Default for VopContext {
    fn default() -> Self {
        Self {
            quant_precision: 5,
            interlaced: false,
            sprite_gmc: false,
            sprite_static: false,
            low_latency_sprite_enable: false,
            no_of_sprite_warping_points: 0,
            sprite_brightness_change: false,
            scalability: false,
            newpred_enable: false,
            reduced_resolution_vop_enable: false,
            complexity_estimation: None,
        }
    }
}
impl VopContext {
    pub fn from_vol(vol: &VolHeader) -> Self {
        Self {
            quant_precision: vol.quant_precision,
            interlaced: vol.interlaced,
            sprite_gmc: matches!(vol.sprite_enable, SpriteEnable::Gmc),
            sprite_static: matches!(vol.sprite_enable, SpriteEnable::Static),
            low_latency_sprite_enable: vol.low_latency_sprite_enable.unwrap_or(false),
            no_of_sprite_warping_points: vol.no_of_sprite_warping_points.unwrap_or(0),
            sprite_brightness_change: vol.sprite_brightness_change.unwrap_or(false),
            scalability: vol.scalability,
            newpred_enable: vol.newpred.is_some(),
            reduced_resolution_vop_enable: vol.reduced_resolution_vop_enable,
            complexity_estimation: vol.complexity_estimation,
        }
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]

pub struct StaticSpriteVop {
    pub warping_points: u8,
    pub trajectory: [[i32; 2]; 4],
    pub brightness_change: Option<i32>,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]

pub struct VopHeader {
    pub coding_type: VopCodingType,
    pub modulo_time_base: u32,
    pub time_increment: u16,
    pub coded: bool,
    pub rounding_type: u8,
    pub intra_dc_vlc_thr: u8,
    pub quant: u16,
    pub fcode_fwd: u8,
    pub fcode_bwd: u8,
    pub sprite_trajectory: Option<SpriteTrajectory>,
    pub static_sprite: Option<StaticSpriteVop>,
    pub top_field_first: bool,
    pub alternate_vertical_scan: bool,
    pub vop_id: Option<u16>,
    pub vop_id_for_prediction: Option<u16>,
}
pub fn vop_id_bits(resolution: u16) -> u8 {
    (vop_time_increment_bits(resolution) + 3).min(15)
}
pub(crate) fn parse_newpred_ids(
    br: &mut BitReader<'_>,
    resolution: u16,
) -> Result<(u16, Option<u16>), crate::media::video_coding::mpeg4::bitreader::BitReaderError> {
    let bits = usize::from(vop_id_bits(resolution));
    let vop_id = br.read_bits(bits)? as u16;
    let for_prediction = if br.read_bool()? {
        Some(br.read_bits(bits)? as u16)
    } else {
        None
    };
    br.read_bool()?;
    Ok((vop_id, for_prediction))
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum VopParseError {
    Truncated,
    MissingStartCode { expected: &'static str, found: u32 },
    MarkerBitMissing,
    BadQuantPrecision(u8),
    ForbiddenFcode,
    UnsupportedBranch(&'static str),
    SpriteTrajectory(SpriteTrajectoryError),
}
impl From<SpriteTrajectoryError> for VopParseError {
    fn from(err: SpriteTrajectoryError) -> Self {
        VopParseError::SpriteTrajectory(err)
    }
}
impl core::fmt::Display for VopParseError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            VopParseError::Truncated => write!(f, "VOP header truncated"),
            VopParseError::MissingStartCode { expected, found } => {
                write!(f, "missing {expected} (found 0x{found:08X})")
            }
            VopParseError::MarkerBitMissing => write!(f, "marker_bit was 0 (expected 1)"),
            VopParseError::BadQuantPrecision(p) => {
                write!(f, "quant_precision {p} is outside the allowed 3..=9 range")
            }
            VopParseError::ForbiddenFcode => {
                write!(f, "vop_fcode_forward/backward of 0 is forbidden")
            }
            VopParseError::UnsupportedBranch(name) => {
                write!(f, "VOP branch '{name}' not supported by round-2 parser")
            }
            VopParseError::SpriteTrajectory(err) => {
                write!(f, "sprite_trajectory decode failed: {err}")
            }
        }
    }
}
impl std::error::Error for VopParseError {}
impl From<BitReaderError> for VopParseError {
    fn from(_: BitReaderError) -> Self {
        VopParseError::Truncated
    }
}
impl From<VopParseError> for VolParseError {
    fn from(err: VopParseError) -> Self {
        match err {
            VopParseError::Truncated => VolParseError::Truncated,
            VopParseError::MissingStartCode { expected, found } => {
                VolParseError::MissingStartCode { expected, found }
            }
            VopParseError::MarkerBitMissing => VolParseError::MarkerBitMissing,
            VopParseError::BadQuantPrecision(_)
            | VopParseError::ForbiddenFcode
            | VopParseError::SpriteTrajectory(_)
            | VopParseError::UnsupportedBranch(_) => VolParseError::UnsupportedFgs,
        }
    }
}
fn read_marker(br: &mut BitReader<'_>) -> Result<(), VopParseError> {
    if br.read_bool()? {
        Ok(())
    } else {
        Err(VopParseError::MarkerBitMissing)
    }
}

pub fn vop_time_increment_bits(resolution: u16) -> u8 {
    if resolution <= 1 {
        return 1;
    }
    let n = u32::from(resolution);
    32 - (n - 1).leading_zeros() as u8
}

pub fn parse_group_of_vop_header(data: &[u8]) -> Result<GovHeader, VopParseError> {
    let mut br = BitReader::new(data);
    let sc = br.read_bits(32)?;
    if sc != GROUP_OF_VOP_START_CODE {
        return Err(VopParseError::MissingStartCode {
            expected: "group_of_vop_start_code",
            found: sc,
        });
    }
    parse_group_of_vop_body(&mut br)
}
fn parse_group_of_vop_body(br: &mut BitReader<'_>) -> Result<GovHeader, VopParseError> {
    let hours = br.read_bits(5)? as u8;
    let minutes = br.read_bits(6)? as u8;
    read_marker(br)?;
    let seconds = br.read_bits(6)? as u8;
    br.skip_bits(2)?; // closed_gov and broken_link
    Ok(GovHeader {
        time_code: TimeCode {
            hours,
            minutes,
            seconds,
        },
    })
}

pub fn parse_vop_header_body(
    br: &mut BitReader<'_>,
    resolution: u16,
    ctx: VopContext,
) -> Result<VopHeader, VopParseError> {
    parse_video_object_plane_body(br, resolution, ctx)
}
fn parse_video_object_plane_body(
    br: &mut BitReader<'_>,
    resolution: u16,
    ctx: VopContext,
) -> Result<VopHeader, VopParseError> {
    if !(3..=9).contains(&ctx.quant_precision) {
        return Err(VopParseError::BadQuantPrecision(ctx.quant_precision));
    }
    let coding_type = VopCodingType::from_bits(br.read_bits(2)?);
    let mut modulo_time_base: u32 = 0;
    loop {
        let bit = br.read_bool()?;
        if !bit {
            break;
        }
        modulo_time_base = modulo_time_base
            .checked_add(1)
            .ok_or(VopParseError::Truncated)?;
    }
    read_marker(br)?;
    let bits = vop_time_increment_bits(resolution) as usize;
    let time_increment = br.read_bits(bits)? as u16;
    read_marker(br)?;
    let coded = br.read_bool()?;
    if !coded {
        return Ok(VopHeader {
            coding_type,
            modulo_time_base,
            time_increment,
            coded: false,
            rounding_type: 0,
            intra_dc_vlc_thr: 0,
            quant: 0,
            fcode_fwd: 0,
            fcode_bwd: 0,
            sprite_trajectory: None,
            static_sprite: None,
            top_field_first: false,
            alternate_vertical_scan: false,
            vop_id: None,
            vop_id_for_prediction: None,
        });
    }
    let (vop_id, vop_id_for_prediction) = if ctx.newpred_enable {
        let (id, for_prediction) = parse_newpred_ids(br, resolution)?;
        (Some(id), for_prediction)
    } else {
        (None, None)
    };
    if ctx.scalability {
        return Err(VopParseError::UnsupportedBranch(
            "scalability (enhancement-layer VOP)",
        ));
    }
    let mut rounding_type: u8 = 0;
    let need_rounding = matches!(coding_type, VopCodingType::P)
        || (matches!(coding_type, VopCodingType::S) && ctx.sprite_gmc);
    if need_rounding {
        rounding_type = br.read_bits(1)? as u8;
    }
    if ctx.reduced_resolution_vop_enable
        && matches!(coding_type, VopCodingType::I | VopCodingType::P)
        && br.read_bool()?
    {
        return Err(VopParseError::UnsupportedBranch(
            "vop_reduced_resolution == 1 (reduced-resolution VOP, subclause 7.6.10)",
        ));
    }
    if let Some(ce) = ctx.complexity_estimation {
        let bits = ce.vop_header_bits(coding_type, ctx.sprite_static);
        br.skip_bits(bits as usize)?;
    }
    let intra_dc_vlc_thr = br.read_bits(3)? as u8;
    let (top_field_first, alternate_vertical_scan) = if ctx.interlaced {
        (br.read_bool()?, br.read_bool()?)
    } else {
        (false, false)
    };
    if matches!(coding_type, VopCodingType::S) && ctx.sprite_static {
        if ctx.low_latency_sprite_enable {
            return Err(VopParseError::UnsupportedBranch(
                "low_latency_sprite_enable",
            ));
        }
        let (warping_points, trajectory) =
            super::sprite::decode_sprite_trajectory_static(br, ctx.no_of_sprite_warping_points)
                .map_err(|_| VopParseError::Truncated)?;
        let brightness_change = if ctx.sprite_brightness_change {
            Some(decode_brightness_change_factor(br)?)
        } else {
            None
        };
        return Ok(VopHeader {
            coding_type,
            modulo_time_base,
            time_increment,
            coded: true,
            rounding_type: 0,
            intra_dc_vlc_thr,
            quant: 0,
            fcode_fwd: 0,
            fcode_bwd: 0,
            sprite_trajectory: None,
            static_sprite: Some(StaticSpriteVop {
                warping_points,
                trajectory,
                brightness_change,
            }),
            top_field_first,
            alternate_vertical_scan,
            vop_id,
            vop_id_for_prediction,
        });
    }
    let sprite_trajectory = if matches!(coding_type, VopCodingType::S) && ctx.sprite_gmc {
        let traj = if ctx.no_of_sprite_warping_points > 0 {
            Some(decode_sprite_trajectory(
                br,
                ctx.no_of_sprite_warping_points,
            )?)
        } else {
            None
        };
        if ctx.sprite_brightness_change {
            return Err(VopParseError::UnsupportedBranch(
                "GMC brightness_change_factor",
            ));
        }
        traj
    } else {
        None
    };
    let quant = br.read_bits(ctx.quant_precision as usize)? as u16;
    let fcode_fwd = if !matches!(coding_type, VopCodingType::I) {
        let f = br.read_bits(3)? as u8;
        if f == 0 {
            return Err(VopParseError::ForbiddenFcode);
        }
        f
    } else {
        0
    };
    let fcode_bwd = if matches!(coding_type, VopCodingType::B) {
        let f = br.read_bits(3)? as u8;
        if f == 0 {
            return Err(VopParseError::ForbiddenFcode);
        }
        f
    } else {
        0
    };
    Ok(VopHeader {
        coding_type,
        modulo_time_base,
        time_increment,
        coded: true,
        rounding_type,
        intra_dc_vlc_thr,
        quant,
        fcode_fwd,
        fcode_bwd,
        sprite_trajectory,
        static_sprite: None,
        top_field_first,
        alternate_vertical_scan,
        vop_id,
        vop_id_for_prediction,
    })
}

fn decode_brightness_change_factor(br: &mut BitReader<'_>) -> Result<i32, VopParseError> {
    let mut ones = 0u32;
    loop {
        if ones == 4 {
            break;
        }
        let bit = br.read_bits(1)?;
        if bit == 0 {
            break;
        }
        ones += 1;
    }
    match ones {
        0 => decode_symmetric_band(br, 5, 1),
        1 => decode_symmetric_band(br, 6, 17),
        2 => decode_symmetric_band(br, 7, 49),
        3 => {
            let code = br.read_bits(9)? as i32;
            Ok(113 + code)
        }
        4 => {
            let code = br.read_bits(10)? as i32;
            Ok(625 + code)
        }
        _ => Err(VopParseError::Truncated),
    }
}
#[inline]
fn decode_symmetric_band(
    br: &mut BitReader<'_>,
    n: usize,
    base: i32,
) -> Result<i32, VopParseError> {
    let code = br.read_bits(n)? as i32;
    let half = 1i32 << (n - 1);
    if code >= half {
        Ok(base + (code - half))
    } else {
        Ok(-(base + (half - 1 - code)))
    }
}
