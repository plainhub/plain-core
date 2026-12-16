// Adapted from oxideav-mpeg4video 0.1.12 for decoding (see SOURCE.json).
use crate::media::video_coding::mpeg4::bitreader::BitReader;
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SpriteTransmitMode {
    Stop,
    Piece,
    Update,
    Pause,
}
impl SpriteTransmitMode {
    #[inline]
    pub fn from_code(code: u32) -> Self {
        match code & 0b11 {
            0b00 => SpriteTransmitMode::Stop,
            0b01 => SpriteTransmitMode::Piece,
            0b10 => SpriteTransmitMode::Update,
            _ => SpriteTransmitMode::Pause,
        }
    }
    #[inline]
    pub fn terminates_loop(self) -> bool {
        matches!(self, SpriteTransmitMode::Stop | SpriteTransmitMode::Pause)
    }
    #[inline]
    pub fn has_piece(self) -> bool {
        matches!(self, SpriteTransmitMode::Piece | SpriteTransmitMode::Update)
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SpritePieceError {
    Truncated,
    MarkerBitMissing,
    InvalidPieceQuant,
    EmptyPiece,
    BrightnessSizeOverflow,
}
impl core::fmt::Display for SpritePieceError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            SpritePieceError::Truncated => write!(f, "sprite piece truncated"),
            SpritePieceError::MarkerBitMissing => {
                write!(f, "decode_sprite_piece marker_bit was 0 (expected 1)")
            }
            SpritePieceError::InvalidPieceQuant => {
                write!(f, "piece_quant was 0 (valid range 1..=31)")
            }
            SpritePieceError::EmptyPiece => {
                write!(f, "piece_width/piece_height was 0")
            }
            SpritePieceError::BrightnessSizeOverflow => {
                write!(
                    f,
                    "brightness_change_factor_size exceeded the 4-bit Table B.35 maximum"
                )
            }
        }
    }
}
impl std::error::Error for SpritePieceError {}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SpritePieceHeader {
    pub piece_quant: u8,
    pub piece_width: u16,
    pub piece_height: u16,
    pub piece_xoffset: u16,
    pub piece_yoffset: u16,
}

pub fn decode_sprite_piece(br: &mut BitReader<'_>) -> Result<SpritePieceHeader, SpritePieceError> {
    let piece_quant = br.read_bits(5).map_err(|_| SpritePieceError::Truncated)? as u8;
    if piece_quant == 0 {
        return Err(SpritePieceError::InvalidPieceQuant);
    }
    let piece_width = br.read_bits(9).map_err(|_| SpritePieceError::Truncated)? as u16;
    let piece_height = br.read_bits(9).map_err(|_| SpritePieceError::Truncated)? as u16;
    if piece_width == 0 || piece_height == 0 {
        return Err(SpritePieceError::EmptyPiece);
    }
    let marker = br.read_bits(1).map_err(|_| SpritePieceError::Truncated)?;
    if marker != 1 {
        return Err(SpritePieceError::MarkerBitMissing);
    }
    let piece_xoffset = br.read_bits(9).map_err(|_| SpritePieceError::Truncated)? as u16;
    let piece_yoffset = br.read_bits(9).map_err(|_| SpritePieceError::Truncated)? as u16;
    Ok(SpritePieceHeader {
        piece_quant,
        piece_width,
        piece_height,
        piece_xoffset,
        piece_yoffset,
    })
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SpritePieceLoopEntry {
    pub mode: SpriteTransmitMode,
    pub header: Option<SpritePieceHeader>,
}
const MAX_PIECE_ITERATIONS: usize = 4096;
pub fn drive_sprite_piece_loop<F>(
    br: &mut BitReader<'_>,
    mut skip_body: F,
) -> Result<Vec<SpritePieceLoopEntry>, SpritePieceError>
where
    F: FnMut(&mut BitReader<'_>, &SpritePieceHeader) -> Result<(), SpritePieceError>,
{
    let mut entries = Vec::new();
    for _ in 0..MAX_PIECE_ITERATIONS {
        let code = br.read_bits(2).map_err(|_| SpritePieceError::Truncated)?;
        let mode = SpriteTransmitMode::from_code(code);
        let header = if mode.has_piece() {
            let hdr = decode_sprite_piece(br)?;
            skip_body(br, &hdr)?;
            Some(hdr)
        } else {
            None
        };
        let terminates = mode.terminates_loop();
        entries.push(SpritePieceLoopEntry { mode, header });
        if terminates {
            return Ok(entries);
        }
    }
    Err(SpritePieceError::Truncated)
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StaticSpriteVopBlock {
    pub warping_points: u8,
    pub trajectory: [[i32; 2]; 4],
    pub brightness_change: Option<i32>,
    pub piece_loop: Vec<SpritePieceLoopEntry>,
}
pub fn parse_static_sprite_vop_block<F>(
    br: &mut BitReader<'_>,
    no_of_sprite_warping_points: u8,
    sprite_brightness_change: bool,
    low_latency_sprite_enable: bool,
    skip_body: F,
) -> Result<StaticSpriteVopBlock, SpritePieceError>
where
    F: FnMut(&mut BitReader<'_>, &SpritePieceHeader) -> Result<(), SpritePieceError>,
{
    let (warping_points, trajectory) = if no_of_sprite_warping_points > 0 {
        crate::media::video_coding::mpeg4::sprite::decode_sprite_trajectory_static(
            br,
            no_of_sprite_warping_points,
        )
        .map_err(|_| SpritePieceError::Truncated)?
    } else {
        (0, [[0i32; 2]; 4])
    };
    let brightness_change = if sprite_brightness_change {
        Some(decode_brightness_change_factor(br)?)
    } else {
        None
    };
    let piece_loop = if low_latency_sprite_enable {
        drive_sprite_piece_loop(br, skip_body)?
    } else {
        Vec::new()
    };
    Ok(StaticSpriteVopBlock {
        warping_points,
        trajectory,
        brightness_change,
        piece_loop,
    })
}
pub fn decode_brightness_change_factor(br: &mut BitReader<'_>) -> Result<i32, SpritePieceError> {
    let mut ones = 0u32;
    loop {
        if ones == 4 {
            break;
        }
        let bit = br.read_bits(1).map_err(|_| SpritePieceError::Truncated)?;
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
            let code = br.read_bits(9).map_err(|_| SpritePieceError::Truncated)? as i32;
            Ok(113 + code)
        }
        4 => {
            let code = br.read_bits(10).map_err(|_| SpritePieceError::Truncated)? as i32;
            Ok(625 + code)
        }
        _ => Err(SpritePieceError::BrightnessSizeOverflow),
    }
}
#[inline]
fn decode_symmetric_band(
    br: &mut BitReader<'_>,
    n: usize,
    base: i32,
) -> Result<i32, SpritePieceError> {
    let code = br.read_bits(n).map_err(|_| SpritePieceError::Truncated)? as i32;
    let half = 1i32 << (n - 1);
    if code >= half {
        Ok(base + (code - half))
    } else {
        Ok(-(base + (half - 1 - code)))
    }
}
