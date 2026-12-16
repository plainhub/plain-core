// Adapted from oxideav-mpeg4video 0.1.12 for decoding (see SOURCE.json).
use crate::media::video_coding::mpeg4::bitreader::{BitReader, BitReaderError};
use crate::media::video_coding::mpeg4::interlaced_information::{
    InterlacedInfoContext, InterlacedInformation, parse_interlaced_information,
};
use crate::media::video_coding::mpeg4::motion::{
    FieldMvPair, MotionParseError, MotionVectorDelta, MvMode, decode_field_motion_vector_pair,
    decode_motion_vector_delta,
};
use crate::media::video_coding::mpeg4::vol::VolHeader;
use crate::media::video_coding::mpeg4::vop::VopCodingType;
#[derive(Debug, Clone, Copy, PartialEq, Eq)]

pub enum BVopMbType {
    Direct,
    Forward,
    Backward,
    Interpolated,
}
impl BVopMbType {
    pub fn has_forward_mv(self) -> bool {
        matches!(self, BVopMbType::Forward | BVopMbType::Interpolated)
    }
    pub fn has_backward_mv(self) -> bool {
        matches!(self, BVopMbType::Backward | BVopMbType::Interpolated)
    }
    pub fn may_have_dbquant(self) -> bool {
        !matches!(self, BVopMbType::Direct)
    }
}

pub fn parse_dbquant(br: &mut BitReader<'_>) -> Result<(u8, i8), BVopMbParseError> {
    if br.read_bool()? {
        let sign = br.read_bool()?;
        Ok((2, if sign { 2 } else { -2 }))
    } else {
        Ok((1, 0))
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]

pub struct BVopMbHeader {
    pub modb: u8,
    pub mb_type: BVopMbType,
    pub mb_type_present: bool,
    pub cbpb: Option<u8>,
    pub mvdf_present: bool,
    pub mvdb_present: bool,
    pub dbquant_delta: Option<i8>,
    pub interlaced_info: Option<InterlacedInformation>,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum BVopMbParseError {
    Truncated,
    InvalidMbType { window: u8 },
    NotBVop(VopCodingType),
    UnsupportedShape(u8),
    UnsupportedChromaFormat(u8),
    Motion(MotionParseError),
}
impl core::fmt::Display for BVopMbParseError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            BVopMbParseError::Truncated => write!(f, "B-VOP macroblock header truncated"),
            BVopMbParseError::InvalidMbType { window } => {
                write!(
                    f,
                    "invalid B-VOP mb_type prefix (next-4-bits = 0b{window:04b})"
                )
            }
            BVopMbParseError::NotBVop(k) => {
                write!(f, "B-VOP parser invoked on non-B VOP type ({k:?})")
            }
            BVopMbParseError::UnsupportedShape(s) => {
                write!(
                    f,
                    "B-VOP macroblock parsing requires rectangular shape (shape={s})"
                )
            }
            BVopMbParseError::UnsupportedChromaFormat(c) => {
                write!(
                    f,
                    "B-VOP macroblock parsing requires 4:2:0 chroma (chroma_format={c})"
                )
            }
            BVopMbParseError::Motion(e) => {
                write!(f, "B-VOP motion-vector body: {e}")
            }
        }
    }
}
impl std::error::Error for BVopMbParseError {}
impl From<BitReaderError> for BVopMbParseError {
    fn from(_: BitReaderError) -> Self {
        BVopMbParseError::Truncated
    }
}
impl From<MotionParseError> for BVopMbParseError {
    fn from(e: MotionParseError) -> Self {
        BVopMbParseError::Motion(e)
    }
}
const MB_TYPE_B4_TABLE: &[(u8, u8, BVopMbType)] = &[
    (0b1, 1, BVopMbType::Direct),
    (0b01, 2, BVopMbType::Interpolated),
    (0b001, 3, BVopMbType::Backward),
    (0b0001, 4, BVopMbType::Forward),
];
fn decode_modb(br: &mut BitReader<'_>) -> Result<(u8, u8, bool, bool), BVopMbParseError> {
    if br.read_bool()? {
        Ok((1, 0b1, false, false))
    } else if br.read_bool()? {
        Ok((2, 0b01, true, false))
    } else {
        Ok((2, 0b00, true, true))
    }
}
fn decode_mb_type(br: &mut BitReader<'_>) -> Result<BVopMbType, BVopMbParseError> {
    let rows: &[(u8, u8, BVopMbType)] = MB_TYPE_B4_TABLE;
    let remaining = br.remaining_bits().min(4);
    if remaining == 0 {
        return Err(BVopMbParseError::Truncated);
    }
    let window = br.next_bits(remaining)? as u8;
    let window_len = remaining as u8;
    for &(code, len, ty) in rows {
        if len <= window_len {
            let shift = window_len - len;
            if (window >> shift) == code {
                br.skip_bits(len as usize)?;
                return Ok(ty);
            }
        }
    }
    Err(BVopMbParseError::InvalidMbType { window })
}

pub fn parse_b_vop_mb_header(
    br: &mut BitReader<'_>,
    vol: &VolHeader,
    vop_coding_type: VopCodingType,
) -> Result<BVopMbHeader, BVopMbParseError> {
    if vop_coding_type != VopCodingType::B {
        return Err(BVopMbParseError::NotBVop(vop_coding_type));
    }
    if vol.video_object_layer_shape != 0 {
        return Err(BVopMbParseError::UnsupportedShape(
            vol.video_object_layer_shape,
        ));
    }
    if let Some(ctrl) = vol.vol_control
        && ctrl.chroma_format != 0b01
    {
        return Err(BVopMbParseError::UnsupportedChromaFormat(
            ctrl.chroma_format,
        ));
    }
    let (_modb_bits, modb, mb_type_present, cbpb_present) = decode_modb(br)?;
    let mb_type = if mb_type_present {
        decode_mb_type(br)?
    } else {
        BVopMbType::Direct
    };
    let cbpb = if cbpb_present {
        Some(br.read_bits(6)? as u8)
    } else {
        None
    };
    let dbquant_delta = if mb_type.may_have_dbquant() && matches!(cbpb, Some(v) if v != 0) {
        let (_bits, delta) = parse_dbquant(br)?;
        Some(delta)
    } else {
        None
    };
    let interlaced_info = if vol.interlaced && mb_type_present {
        let any_block_coded = matches!(cbpb, Some(v) if v != 0);
        let ctx = InterlacedInfoContext::b_vop(mb_type, any_block_coded);
        Some(parse_interlaced_information(br, &ctx)?)
    } else {
        None
    };
    Ok(BVopMbHeader {
        modb,
        mb_type,
        mb_type_present,
        cbpb,
        mvdf_present: mb_type.has_forward_mv(),
        mvdb_present: mb_type.has_backward_mv(),
        dbquant_delta,
        interlaced_info,
    })
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]

pub enum BVopMvBody {
    Frame(MotionVectorDelta),
    Field(FieldMvPair),
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]

pub struct BVopMotionVectors {
    pub forward: Option<BVopMvBody>,
    pub backward: Option<BVopMvBody>,
    pub direct: Option<MotionVectorDelta>,
}

pub fn decode_b_vop_mb_motion_vectors(
    br: &mut BitReader<'_>,
    mb_type: BVopMbType,
    field_prediction: bool,
    vop_fcode_forward: u8,
    vop_fcode_backward: u8,
) -> Result<BVopMotionVectors, BVopMbParseError> {
    if field_prediction && mb_type == BVopMbType::Direct {
        return Err(BVopMbParseError::Motion(
            MotionParseError::InvalidFieldPredictionContext,
        ));
    }
    let decode_direction =
        |br: &mut BitReader<'_>, mode: MvMode, fcode: u8| -> Result<BVopMvBody, BVopMbParseError> {
            if field_prediction {
                Ok(BVopMvBody::Field(decode_field_motion_vector_pair(
                    br, mode, fcode,
                )?))
            } else {
                Ok(BVopMvBody::Frame(decode_motion_vector_delta(
                    br, mode, fcode,
                )?))
            }
        };
    let forward = if mb_type.has_forward_mv() {
        Some(decode_direction(br, MvMode::Forward, vop_fcode_forward)?)
    } else {
        None
    };
    let backward = if mb_type.has_backward_mv() {
        Some(decode_direction(br, MvMode::Backward, vop_fcode_backward)?)
    } else {
        None
    };
    let direct = if mb_type == BVopMbType::Direct {
        Some(decode_motion_vector_delta(br, MvMode::Direct, 1)?)
    } else {
        None
    };
    Ok(BVopMotionVectors {
        forward,
        backward,
        direct,
    })
}
