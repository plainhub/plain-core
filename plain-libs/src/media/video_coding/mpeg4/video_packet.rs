// Adapted from oxideav-mpeg4video 0.1.12 for decoding (see SOURCE.json).
use crate::media::video_coding::mpeg4::bitreader::{BitReader, BitReaderError};
use crate::media::video_coding::mpeg4::vop::VopCodingType;
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum VideoPacketParseError {
    Truncated,
    ResyncDisabled,
    MissingResyncMarker { expected_bits: u8, observed: u32 },
    MacroblockNumberOutOfRange { value: u32, total: u32 },
    ForbiddenQuantScale,
    ForbiddenFcode,
    BadQuantPrecision(u8),
    UnsupportedBranch(&'static str),
}
impl core::fmt::Display for VideoPacketParseError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            VideoPacketParseError::Truncated => write!(f, "video_packet_header truncated"),
            VideoPacketParseError::ResyncDisabled => {
                write!(f, "resync_marker_disable is set; no video packets allowed")
            }
            VideoPacketParseError::MissingResyncMarker {
                expected_bits,
                observed,
            } => write!(
                f,
                "expected resync_marker ({expected_bits} bits), found 0x{observed:08X}"
            ),
            VideoPacketParseError::MacroblockNumberOutOfRange { value, total } => {
                write!(f, "macroblock_number {value} >= total {total}")
            }
            VideoPacketParseError::ForbiddenQuantScale => {
                write!(f, "quant_scale of 0 is forbidden")
            }
            VideoPacketParseError::ForbiddenFcode => {
                write!(f, "vop_fcode_forward/backward of 0 is forbidden")
            }
            VideoPacketParseError::BadQuantPrecision(p) => {
                write!(f, "quant_precision {p} is outside the allowed 3..=9 range")
            }
            VideoPacketParseError::UnsupportedBranch(name) => {
                write!(f, "video_packet_header branch '{name}' not supported")
            }
        }
    }
}
impl std::error::Error for VideoPacketParseError {}
impl From<BitReaderError> for VideoPacketParseError {
    fn from(_: BitReaderError) -> Self {
        VideoPacketParseError::Truncated
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]

pub struct VideoPacketContext {
    pub coding_type: VopCodingType,
    pub fcode_fwd: u8,
    pub fcode_bwd: u8,
    pub quant_precision: u8,
    pub time_increment_resolution: u16,
    pub video_object_layer_shape: u8,
    pub resync_marker_disable: bool,
    pub newpred_enable: bool,
    pub reduced_resolution_vop_enable: bool,
    pub no_of_sprite_warping_points: u8,
    pub sprite_gmc: bool,
    pub total_macroblocks: u32,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]

pub struct VideoPacketHeader {
    pub macroblock_number: u32,
    pub quant_scale: u16,
    pub header_extension_code: bool,
    pub modulo_time_base: Option<u32>,
    pub vop_time_increment: Option<u16>,
    pub vop_coding_type: Option<VopCodingType>,
    pub intra_dc_vlc_thr: Option<u8>,
    pub vop_fcode_forward: Option<u8>,
    pub vop_fcode_backward: Option<u8>,
    pub sprite_trajectory: Option<crate::media::video_coding::mpeg4::sprite::SpriteTrajectory>,
    pub vop_id: Option<u16>,
    pub vop_id_for_prediction: Option<u16>,
}

pub fn macroblock_number_bit_width(total_macroblocks: u32) -> u8 {
    if total_macroblocks <= 2 {
        return 1;
    }
    32 - (total_macroblocks - 1).leading_zeros() as u8
}

pub fn total_macroblocks(video_object_layer_width: u32, video_object_layer_height: u32) -> u32 {
    let mb_cols = video_object_layer_width.div_ceil(16);
    let mb_rows = video_object_layer_height.div_ceil(16);
    mb_cols.saturating_mul(mb_rows)
}

pub fn resync_marker_length(coding_type: VopCodingType, fcode_fwd: u8, fcode_bwd: u8) -> u8 {
    match coding_type {
        VopCodingType::I => 17,
        VopCodingType::P | VopCodingType::S => {
            let fcode = fcode_fwd.max(1) as u32;
            (15 + fcode + 1) as u8
        }
        VopCodingType::B => {
            let fcode = fcode_fwd.max(fcode_bwd).max(1) as u32;
            let zeros = (15 + fcode).max(17); // §6.3.3: max over the zeros
            (zeros + 1) as u8
        }
    }
}

pub fn consume_next_resync_marker(br: &mut BitReader<'_>) -> Result<(), VideoPacketParseError> {
    let zero = br.read_bool()?;
    if zero {
        return Err(VideoPacketParseError::MissingResyncMarker {
            expected_bits: 0,
            observed: 1,
        });
    }
    while !br.is_byte_aligned() {
        let one = br.read_bool()?;
        if !one {
            return Err(VideoPacketParseError::MissingResyncMarker {
                expected_bits: 0,
                observed: 0,
            });
        }
    }
    Ok(())
}

pub fn probe_resync_marker(
    br: &BitReader<'_>,
    coding_type: VopCodingType,
    fcode_fwd: u8,
    fcode_bwd: u8,
) -> bool {
    if !br.is_byte_aligned() {
        return false;
    }
    let n = resync_marker_length(coding_type, fcode_fwd, fcode_bwd) as usize;
    if br.remaining_bits() < n {
        return false;
    }
    let bits = match br.next_bits(n) {
        Ok(v) => v,
        Err(_) => return false,
    };
    bits == 1
}
fn read_resync_marker(
    br: &mut BitReader<'_>,
    coding_type: VopCodingType,
    fcode_fwd: u8,
    fcode_bwd: u8,
) -> Result<(), VideoPacketParseError> {
    if !br.is_byte_aligned() {
        return Err(VideoPacketParseError::MissingResyncMarker {
            expected_bits: resync_marker_length(coding_type, fcode_fwd, fcode_bwd),
            observed: 0,
        });
    }
    let n = resync_marker_length(coding_type, fcode_fwd, fcode_bwd);
    let bits = br.read_bits(n as usize)?;
    if bits != 1 {
        return Err(VideoPacketParseError::MissingResyncMarker {
            expected_bits: n,
            observed: bits,
        });
    }
    Ok(())
}
fn read_modulo_time_base(br: &mut BitReader<'_>) -> Result<u32, VideoPacketParseError> {
    let mut count: u32 = 0;
    loop {
        let bit = br.read_bool()?;
        if !bit {
            break;
        }
        count = count
            .checked_add(1)
            .ok_or(VideoPacketParseError::Truncated)?;
    }
    Ok(count)
}
fn read_marker(br: &mut BitReader<'_>) -> Result<(), VideoPacketParseError> {
    if br.read_bool()? {
        Ok(())
    } else {
        Err(VideoPacketParseError::Truncated)
    }
}

pub fn parse_video_packet_header(
    br: &mut BitReader<'_>,
    ctx: &VideoPacketContext,
) -> Result<VideoPacketHeader, VideoPacketParseError> {
    if ctx.resync_marker_disable {
        return Err(VideoPacketParseError::ResyncDisabled);
    }
    if ctx.video_object_layer_shape != 0 {
        return Err(VideoPacketParseError::UnsupportedBranch(
            "non-rectangular shape",
        ));
    }
    if !(3..=9).contains(&ctx.quant_precision) {
        return Err(VideoPacketParseError::BadQuantPrecision(
            ctx.quant_precision,
        ));
    }
    consume_next_resync_marker(br)?;
    read_resync_marker(br, ctx.coding_type, ctx.fcode_fwd, ctx.fcode_bwd)?;
    let mb_bits = macroblock_number_bit_width(ctx.total_macroblocks);
    let macroblock_number = br.read_bits(mb_bits as usize)?;
    if ctx.total_macroblocks > 0 && macroblock_number >= ctx.total_macroblocks {
        return Err(VideoPacketParseError::MacroblockNumberOutOfRange {
            value: macroblock_number,
            total: ctx.total_macroblocks,
        });
    }
    let quant_scale = br.read_bits(ctx.quant_precision as usize)? as u16;
    if quant_scale == 0 {
        return Err(VideoPacketParseError::ForbiddenQuantScale);
    }
    let header_extension_code = br.read_bool()?;
    if !header_extension_code {
        let (vop_id, vop_id_for_prediction) = parse_packet_newpred(br, ctx)?;
        return Ok(VideoPacketHeader {
            macroblock_number,
            quant_scale,
            header_extension_code: false,
            modulo_time_base: None,
            vop_time_increment: None,
            vop_coding_type: None,
            intra_dc_vlc_thr: None,
            vop_fcode_forward: None,
            vop_fcode_backward: None,
            sprite_trajectory: None,
            vop_id,
            vop_id_for_prediction,
        });
    }
    let mtb = read_modulo_time_base(br)?;
    read_marker(br)?;
    let bits = crate::media::video_coding::mpeg4::vop::vop_time_increment_bits(
        ctx.time_increment_resolution,
    ) as usize;
    let vop_time_increment = br.read_bits(bits)? as u16;
    read_marker(br)?;
    let vop_coding_type = VopCodingType::from_bits(br.read_bits(2)?);
    let intra_dc_vlc_thr = br.read_bits(3)? as u8;
    let sprite_trajectory = if matches!(vop_coding_type, VopCodingType::S)
        && ctx.sprite_gmc
        && ctx.no_of_sprite_warping_points > 0
    {
        Some(
            crate::media::video_coding::mpeg4::sprite::decode_sprite_trajectory(
                br,
                ctx.no_of_sprite_warping_points,
            )
            .map_err(|_| VideoPacketParseError::UnsupportedBranch("sprite_trajectory"))?,
        )
    } else {
        None
    };
    if ctx.reduced_resolution_vop_enable
        && matches!(vop_coding_type, VopCodingType::I | VopCodingType::P)
        && br.read_bool()?
    {
        return Err(VideoPacketParseError::UnsupportedBranch(
            "vop_reduced_resolution == 1 in video_packet_header extension",
        ));
    }
    let vop_fcode_forward = if !matches!(vop_coding_type, VopCodingType::I) {
        let v = br.read_bits(3)? as u8;
        if v == 0 {
            return Err(VideoPacketParseError::ForbiddenFcode);
        }
        Some(v)
    } else {
        None
    };
    let vop_fcode_backward = if matches!(vop_coding_type, VopCodingType::B) {
        let v = br.read_bits(3)? as u8;
        if v == 0 {
            return Err(VideoPacketParseError::ForbiddenFcode);
        }
        Some(v)
    } else {
        None
    };
    let (vop_id, vop_id_for_prediction) = parse_packet_newpred(br, ctx)?;
    Ok(VideoPacketHeader {
        macroblock_number,
        quant_scale,
        header_extension_code: true,
        modulo_time_base: Some(mtb),
        vop_time_increment: Some(vop_time_increment),
        vop_coding_type: Some(vop_coding_type),
        intra_dc_vlc_thr: Some(intra_dc_vlc_thr),
        vop_fcode_forward,
        vop_fcode_backward,
        sprite_trajectory,
        vop_id,
        vop_id_for_prediction,
    })
}
fn parse_packet_newpred(
    br: &mut BitReader<'_>,
    ctx: &VideoPacketContext,
) -> Result<(Option<u16>, Option<u16>), VideoPacketParseError> {
    if !ctx.newpred_enable {
        return Ok((None, None));
    }
    let (id, for_prediction) = crate::media::video_coding::mpeg4::vop::parse_newpred_ids(
        br,
        ctx.time_increment_resolution,
    )?;
    Ok((Some(id), for_prediction))
}
