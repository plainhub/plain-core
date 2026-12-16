// Adapted from oxideav-mpeg4video 0.1.12 for decoding (see SOURCE.json).
use crate::media::video_coding::mpeg4::bitreader::{BitReader, BitReaderError};
use crate::media::video_coding::mpeg4::bvop::BVopMbType;
use crate::media::video_coding::mpeg4::macroblock::DerivedMbType;
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DctType {
    Frame,
    Field,
}
impl DctType {
    pub fn from_bit(bit: bool) -> Self {
        if bit { DctType::Field } else { DctType::Frame }
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FieldReference {
    Top,
    Bottom,
}
impl FieldReference {
    pub fn from_bit(bit: bool) -> Self {
        if bit {
            FieldReference::Bottom
        } else {
            FieldReference::Top
        }
    }
    pub fn as_bit(self) -> bool {
        matches!(self, FieldReference::Bottom)
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FieldPrediction {
    pub forward: Option<(FieldReference, FieldReference)>,
    pub backward: Option<(FieldReference, FieldReference)>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InterlacedInformation {
    pub dct_type: Option<DctType>,
    pub field_prediction: Option<FieldPrediction>,
    pub field_prediction_guard_fired: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum McSel {
    Off,
    On,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InterlacedInfoContext {
    IVop {
        mb_type: DerivedMbType,
    },
    PVop {
        mb_type: DerivedMbType,
        any_block_coded: bool,
    },
    BVop {
        mb_type: BVopMbType,
        any_block_coded: bool,
    },
    SGmcVopGmc {
        any_block_coded: bool,
    },
    SGmcVop {
        mb_type: DerivedMbType,
        any_block_coded: bool,
    },
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InterlacedInfoContextError {
    IVopWithInterMbType(DerivedMbType),
    SGmcVopWithHighMbType(DerivedMbType),
}
impl core::fmt::Display for InterlacedInfoContextError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            InterlacedInfoContextError::IVopWithInterMbType(mb) => write!(
                f,
                "§6.2.6.3: I-VOP macroblock must be intra-coded, got {mb:?}"
            ),
            InterlacedInfoContextError::SGmcVopWithHighMbType(mb) => write!(
                f,
                "§6.2.6.3: S(GMC)-VOP macroblock for field_prediction gate \
                 requires derived_mb_type < 2, got {mb:?}"
            ),
        }
    }
}
impl std::error::Error for InterlacedInfoContextError {}
impl InterlacedInfoContext {
    pub fn i_vop(mb_type: DerivedMbType) -> Result<Self, InterlacedInfoContextError> {
        if mb_type.is_intra() {
            Ok(InterlacedInfoContext::IVop { mb_type })
        } else {
            Err(InterlacedInfoContextError::IVopWithInterMbType(mb_type))
        }
    }
    pub fn p_vop(mb_type: DerivedMbType, any_block_coded: bool) -> Self {
        InterlacedInfoContext::PVop {
            mb_type,
            any_block_coded,
        }
    }
    pub fn b_vop(mb_type: BVopMbType, any_block_coded: bool) -> Self {
        InterlacedInfoContext::BVop {
            mb_type,
            any_block_coded,
        }
    }
    pub fn s_gmc_vop(
        mb_type: DerivedMbType,
        mcsel: McSel,
        any_block_coded: bool,
    ) -> Result<Self, InterlacedInfoContextError> {
        match mb_type {
            DerivedMbType::Inter | DerivedMbType::InterQ => Ok(match mcsel {
                McSel::On => InterlacedInfoContext::SGmcVopGmc { any_block_coded },
                McSel::Off => InterlacedInfoContext::SGmcVop {
                    mb_type,
                    any_block_coded,
                },
            }),
            _ => Err(InterlacedInfoContextError::SGmcVopWithHighMbType(mb_type)),
        }
    }
}
pub fn dct_type_present(ctx: &InterlacedInfoContext) -> bool {
    match *ctx {
        InterlacedInfoContext::IVop { .. } => true,
        InterlacedInfoContext::PVop {
            mb_type,
            any_block_coded,
        }
        | InterlacedInfoContext::SGmcVop {
            mb_type,
            any_block_coded,
        } => mb_type.is_intra() || any_block_coded,
        InterlacedInfoContext::SGmcVopGmc { any_block_coded } => any_block_coded,
        InterlacedInfoContext::BVop {
            any_block_coded, ..
        } => any_block_coded,
    }
}
pub fn field_prediction_present(ctx: &InterlacedInfoContext) -> bool {
    match *ctx {
        InterlacedInfoContext::IVop { .. } => false,
        InterlacedInfoContext::SGmcVopGmc { .. } => false,
        InterlacedInfoContext::PVop { mb_type, .. } => {
            matches!(mb_type, DerivedMbType::Inter | DerivedMbType::InterQ)
        }
        InterlacedInfoContext::SGmcVop { .. } => true,
        InterlacedInfoContext::BVop { mb_type, .. } => !matches!(mb_type, BVopMbType::Direct),
    }
}
fn forward_reference_pair_present(ctx: &InterlacedInfoContext) -> bool {
    match *ctx {
        InterlacedInfoContext::IVop { .. } | InterlacedInfoContext::SGmcVopGmc { .. } => false,
        InterlacedInfoContext::PVop { .. } | InterlacedInfoContext::SGmcVop { .. } => true,
        InterlacedInfoContext::BVop { mb_type, .. } => !matches!(mb_type, BVopMbType::Backward),
    }
}
fn backward_reference_pair_present(ctx: &InterlacedInfoContext) -> bool {
    match *ctx {
        InterlacedInfoContext::BVop { mb_type, .. } => !matches!(mb_type, BVopMbType::Forward),
        _ => false,
    }
}
pub fn parse_interlaced_information(
    br: &mut BitReader<'_>,
    ctx: &InterlacedInfoContext,
) -> Result<InterlacedInformation, BitReaderError> {
    let dct_type = if dct_type_present(ctx) {
        Some(DctType::from_bit(br.read_bool()?))
    } else {
        None
    };
    let (field_prediction, guard_fired) = if field_prediction_present(ctx) {
        let bit = br.read_bool()?;
        if !bit {
            (None, true)
        } else {
            let forward = if forward_reference_pair_present(ctx) {
                let top = FieldReference::from_bit(br.read_bool()?);
                let bottom = FieldReference::from_bit(br.read_bool()?);
                Some((top, bottom))
            } else {
                None
            };
            let backward = if backward_reference_pair_present(ctx) {
                let top = FieldReference::from_bit(br.read_bool()?);
                let bottom = FieldReference::from_bit(br.read_bool()?);
                Some((top, bottom))
            } else {
                None
            };
            (Some(FieldPrediction { forward, backward }), true)
        }
    } else {
        (None, false)
    };
    Ok(InterlacedInformation {
        dct_type,
        field_prediction,
        field_prediction_guard_fired: guard_fired,
    })
}
