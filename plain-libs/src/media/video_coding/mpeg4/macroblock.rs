// Adapted from oxideav-mpeg4video 0.1.12 for decoding (see SOURCE.json).
use crate::media::video_coding::mpeg4::bitreader::{BitReader, BitReaderError};
use crate::media::video_coding::mpeg4::interlaced_information::{
    InterlacedInfoContext, InterlacedInformation, McSel, parse_interlaced_information,
};
use crate::media::video_coding::mpeg4::vol::{SpriteEnable, VolHeader};
use crate::media::video_coding::mpeg4::vop::VopCodingType;
#[derive(Debug, Clone, Copy, PartialEq, Eq)]

pub enum DerivedMbType {
    Inter,
    InterQ,
    Inter4V,
    Intra,
    IntraQ,
}
impl DerivedMbType {
    pub fn as_u8(self) -> u8 {
        match self {
            DerivedMbType::Inter => 0,
            DerivedMbType::InterQ => 1,
            DerivedMbType::Inter4V => 2,
            DerivedMbType::Intra => 3,
            DerivedMbType::IntraQ => 4,
        }
    }
    pub fn is_intra(self) -> bool {
        matches!(self, DerivedMbType::Intra | DerivedMbType::IntraQ)
    }
    pub fn has_dquant(self) -> bool {
        matches!(self, DerivedMbType::InterQ | DerivedMbType::IntraQ)
    }
    pub fn from_raw(raw: u8) -> Option<Self> {
        Some(match raw {
            0 => DerivedMbType::Inter,
            1 => DerivedMbType::InterQ,
            2 => DerivedMbType::Inter4V,
            3 => DerivedMbType::Intra,
            4 => DerivedMbType::IntraQ,
            _ => return None,
        })
    }
}

pub fn dquant_value(code: u8) -> i8 {
    match code & 0b11 {
        0b00 => -1,
        0b01 => -2,
        0b10 => 1,
        0b11 => 2,
        _ => unreachable!("masked to 2 bits"),
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]

pub struct MacroblockHeader {
    pub not_coded: bool,
    pub mb_type: Option<DerivedMbType>,
    pub cbpc: u8,
    pub ac_pred_flag: bool,
    pub cbpy: u8,
    pub dquant_delta: Option<i8>,
    pub interlaced_info: Option<InterlacedInformation>,
    pub mcsel: Option<bool>,
}
impl MacroblockHeader {
    pub const SKIPPED: Self = Self {
        not_coded: true,
        mb_type: None,
        cbpc: 0,
        ac_pred_flag: false,
        cbpy: 0,
        dquant_delta: None,
        interlaced_info: None,
        mcsel: None,
    };
    pub const SKIPPED_GMC: Self = Self {
        not_coded: true,
        mb_type: None,
        cbpc: 0,
        ac_pred_flag: false,
        cbpy: 0,
        dquant_delta: None,
        interlaced_info: None,
        mcsel: Some(true),
    };
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum MacroblockParseError {
    Truncated,
    InvalidMcbpc { window: u16 },
    InvalidCbpy { window: u8 },
    UnsupportedVopKind(VopCodingType),
    UnsupportedShape(u8),
    InvalidInterlacedContext,
}
impl core::fmt::Display for MacroblockParseError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            MacroblockParseError::Truncated => write!(f, "macroblock header truncated"),
            MacroblockParseError::InvalidMcbpc { window } => {
                write!(f, "invalid mcbpc prefix (next-9-bits = 0b{window:09b})")
            }
            MacroblockParseError::InvalidCbpy { window } => {
                write!(f, "invalid cbpy prefix (next-6-bits = 0b{window:06b})")
            }
            MacroblockParseError::UnsupportedVopKind(k) => {
                write!(f, "macroblock parsing not yet wired for VOP type {k:?}")
            }
            MacroblockParseError::UnsupportedShape(s) => {
                write!(
                    f,
                    "macroblock parsing requires rectangular shape (shape={s})"
                )
            }
            MacroblockParseError::InvalidInterlacedContext => {
                write!(
                    f,
                    "§6.2.6.3 interlaced_information() context inconsistent with VOP coding type"
                )
            }
        }
    }
}
impl std::error::Error for MacroblockParseError {}
impl From<BitReaderError> for MacroblockParseError {
    fn from(_: BitReaderError) -> Self {
        MacroblockParseError::Truncated
    }
}
const MCBPC_I_TABLE: &[(u16, u8, u8, u8)] = &[
    (0b1, 1, 3, 0b00),
    (0b001, 3, 3, 0b01),
    (0b010, 3, 3, 0b10),
    (0b011, 3, 3, 0b11),
    (0b0001, 4, 4, 0b00),
    (0b00_0001, 6, 4, 0b01),
    (0b00_0010, 6, 4, 0b10),
    (0b00_0011, 6, 4, 0b11),
    (0b0_0000_0001, 9, 5, 0),
];
const MCBPC_P_TABLE: &[(u16, u8, u8, u8)] = &[
    (0b1, 1, 0, 0b00),
    (0b0011, 4, 0, 0b01),
    (0b0010, 4, 0, 0b10),
    (0b00_0101, 6, 0, 0b11),
    (0b011, 3, 1, 0b00),
    (0b000_0111, 7, 1, 0b01),
    (0b000_0110, 7, 1, 0b10),
    (0b0_0000_0101, 9, 1, 0b11),
    (0b010, 3, 2, 0b00),
    (0b000_0101, 7, 2, 0b01),
    (0b000_0100, 7, 2, 0b10),
    (0b0000_0101, 8, 2, 0b11),
    (0b0_0011, 5, 3, 0b00),
    (0b0000_0100, 8, 3, 0b01),
    (0b0000_0011, 8, 3, 0b10),
    (0b000_0011, 7, 3, 0b11),
    (0b00_0100, 6, 4, 0b00),
    (0b0_0000_0100, 9, 4, 0b01),
    (0b0_0000_0011, 9, 4, 0b10),
    (0b0_0000_0010, 9, 4, 0b11),
    (0b0_0000_0001, 9, 5, 0),
];
const CBPY_4_TABLE: &[(u8, u8, u8, u8)] = &[
    (0b0011, 4, 0b0000, 0b1111),
    (0b0_0101, 5, 0b0001, 0b1110),
    (0b0_0100, 5, 0b0010, 0b1101),
    (0b1001, 4, 0b0011, 0b1100),
    (0b0_0011, 5, 0b0100, 0b1011),
    (0b0111, 4, 0b0101, 0b1010),
    (0b00_0010, 6, 0b0110, 0b1001),
    (0b1011, 4, 0b0111, 0b1000),
    (0b0_0010, 5, 0b1000, 0b0111),
    (0b00_0011, 6, 0b1001, 0b0110),
    (0b0101, 4, 0b1010, 0b0101),
    (0b1010, 4, 0b1011, 0b0100),
    (0b0100, 4, 0b1100, 0b0011),
    (0b1000, 4, 0b1101, 0b0010),
    (0b0110, 4, 0b1110, 0b0001),
    (0b11, 2, 0b1111, 0b0000),
];
fn match_vlc_u16<T: Copy>(
    table: &[(u16, u8, T, T)],
    window: u16,
    window_len: u8,
) -> Option<(u8, T, T)> {
    for &(code, len, a, b) in table {
        if len <= window_len {
            let shift = window_len - len;
            if (window >> shift) == code {
                return Some((len, a, b));
            }
        }
    }
    None
}
fn match_vlc_u8<T: Copy>(
    table: &[(u8, u8, T, T)],
    window: u8,
    window_len: u8,
) -> Option<(u8, T, T)> {
    for &(code, len, a, b) in table {
        if len <= window_len {
            let shift = window_len - len;
            if (window >> shift) == code {
                return Some((len, a, b));
            }
        }
    }
    None
}
pub(crate) const MCBPC_I: &[(u16, u8, u8, u8)] = MCBPC_I_TABLE;
pub(crate) const MCBPC_P: &[(u16, u8, u8, u8)] = MCBPC_P_TABLE;
pub(crate) fn decode_mcbpc(
    br: &mut BitReader<'_>,
    table: &[(u16, u8, u8, u8)],
) -> Result<(u8, u8, u8), MacroblockParseError> {
    let remaining = br.remaining_bits().min(9);
    if remaining == 0 {
        return Err(MacroblockParseError::Truncated);
    }
    let window = br.next_bits(remaining)? as u16;
    match match_vlc_u16(table, window, remaining as u8) {
        Some((len, mb_type, cbpc)) => {
            br.skip_bits(len as usize)?;
            Ok((len, mb_type, cbpc))
        }
        None => Err(MacroblockParseError::InvalidMcbpc { window }),
    }
}
pub(crate) fn decode_cbpy4(br: &mut BitReader<'_>) -> Result<(u8, u8, u8), MacroblockParseError> {
    let remaining = br.remaining_bits().min(6);
    if remaining == 0 {
        return Err(MacroblockParseError::Truncated);
    }
    let window = br.next_bits(remaining)? as u8;
    match match_vlc_u8(CBPY_4_TABLE, window, remaining as u8) {
        Some((len, a, b)) => {
            br.skip_bits(len as usize)?;
            Ok((len, a, b))
        }
        None => Err(MacroblockParseError::InvalidCbpy { window }),
    }
}

pub fn parse_macroblock_header(
    br: &mut BitReader<'_>,
    vop_coding_type: VopCodingType,
    vol: &VolHeader,
) -> Result<MacroblockHeader, MacroblockParseError> {
    if vol.video_object_layer_shape != 0 {
        return Err(MacroblockParseError::UnsupportedShape(
            vol.video_object_layer_shape,
        ));
    }
    let is_s_gmc =
        vop_coding_type == VopCodingType::S && matches!(vol.sprite_enable, SpriteEnable::Gmc);
    let (mcbpc_table, vop_has_not_coded) = match vop_coding_type {
        VopCodingType::I => (MCBPC_I_TABLE, false),
        VopCodingType::P => (MCBPC_P_TABLE, true),
        VopCodingType::S if is_s_gmc => (MCBPC_P_TABLE, true),
        VopCodingType::B | VopCodingType::S => {
            return Err(MacroblockParseError::UnsupportedVopKind(vop_coding_type));
        }
    };
    loop {
        let not_coded = if vop_has_not_coded {
            br.read_bool()?
        } else {
            false
        };
        if not_coded {
            return Ok(if is_s_gmc {
                MacroblockHeader::SKIPPED_GMC
            } else {
                MacroblockHeader::SKIPPED
            });
        }
        let (_len, mb_type_raw, cbpc) = decode_mcbpc(br, mcbpc_table)?;
        if mb_type_raw == 5 {
            continue;
        }
        let mb_type = match mb_type_raw {
            0 => DerivedMbType::Inter,
            1 => DerivedMbType::InterQ,
            2 => DerivedMbType::Inter4V,
            3 => DerivedMbType::Intra,
            4 => DerivedMbType::IntraQ,
            other => unreachable!("MCBPC table emitted unexpected mb_type {other}"),
        };
        let mcsel = if is_s_gmc && matches!(mb_type, DerivedMbType::Inter | DerivedMbType::InterQ) {
            Some(br.read_bool()?)
        } else {
            None
        };
        let ac_pred_flag = if mb_type.is_intra() {
            br.read_bool()?
        } else {
            false
        };
        let (_clen, cbpy_intra, cbpy_inter) = decode_cbpy4(br)?;
        let cbpy = if mb_type.is_intra() {
            cbpy_intra
        } else {
            cbpy_inter
        };
        let dquant_delta = if mb_type.has_dquant() {
            let code = br.read_bits(2)? as u8;
            Some(dquant_value(code))
        } else {
            None
        };
        let interlaced_info = if vol.interlaced {
            let any_block_coded = cbpy != 0 || cbpc != 0;
            let ctx = match vop_coding_type {
                VopCodingType::I => Some(
                    InterlacedInfoContext::i_vop(mb_type)
                        .map_err(|_| MacroblockParseError::InvalidInterlacedContext)?,
                ),
                VopCodingType::P => Some(InterlacedInfoContext::p_vop(mb_type, any_block_coded)),
                VopCodingType::S if is_s_gmc => match mb_type {
                    DerivedMbType::Inter | DerivedMbType::InterQ => {
                        let mc = if mcsel == Some(true) {
                            McSel::On
                        } else {
                            McSel::Off
                        };
                        Some(
                            InterlacedInfoContext::s_gmc_vop(mb_type, mc, any_block_coded)
                                .map_err(|_| MacroblockParseError::InvalidInterlacedContext)?,
                        )
                    }
                    _ => Some(InterlacedInfoContext::p_vop(mb_type, any_block_coded)),
                },
                VopCodingType::B | VopCodingType::S => {
                    return Err(MacroblockParseError::UnsupportedVopKind(vop_coding_type));
                }
            };
            match ctx {
                Some(ctx) => Some(parse_interlaced_information(br, &ctx)?),
                None => None,
            }
        } else {
            None
        };
        return Ok(MacroblockHeader {
            not_coded: false,
            mb_type: Some(mb_type),
            cbpc,
            ac_pred_flag,
            cbpy,
            dquant_delta,
            interlaced_info,
            mcsel,
        });
    }
}
