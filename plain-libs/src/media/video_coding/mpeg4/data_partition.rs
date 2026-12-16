// Adapted from oxideav-mpeg4video 0.1.12 for decoding (see SOURCE.json).
use crate::media::video_coding::mpeg4::bitreader::BitReader;
use crate::media::video_coding::mpeg4::macroblock::{
    DerivedMbType, MCBPC_I, MCBPC_P, MacroblockParseError, decode_cbpy4, decode_mcbpc,
};
use crate::media::video_coding::mpeg4::texture::{DcComponent, TextureParseError, decode_intra_dc};

pub const DC_MARKER: u32 = 0b110_1011_0000_0000_0001;

pub const DC_MARKER_BITS: usize = 19;

pub const MOTION_MARKER: u32 = 0b1_1111_0000_0000_0001;

pub const MOTION_MARKER_BITS: usize = 17;
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum DataPartitionError {
    Truncated,
    Macroblock(MacroblockParseError),
    Texture(TextureParseError),
    MarkerNotFound { decoded: usize },
}
impl core::fmt::Display for DataPartitionError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            DataPartitionError::Truncated => write!(f, "data-partitioned layer truncated"),
            DataPartitionError::Macroblock(e) => write!(f, "macroblock field: {e}"),
            DataPartitionError::Texture(e) => write!(f, "intra-DC field: {e}"),
            DataPartitionError::MarkerNotFound { decoded } => {
                write!(f, "partition marker not found after {decoded} macroblocks")
            }
        }
    }
}
impl std::error::Error for DataPartitionError {}
impl From<crate::media::video_coding::mpeg4::bitreader::BitReaderError> for DataPartitionError {
    fn from(_: crate::media::video_coding::mpeg4::bitreader::BitReaderError) -> Self {
        DataPartitionError::Truncated
    }
}
impl From<MacroblockParseError> for DataPartitionError {
    fn from(e: MacroblockParseError) -> Self {
        DataPartitionError::Macroblock(e)
    }
}
impl From<TextureParseError> for DataPartitionError {
    fn from(e: TextureParseError) -> Self {
        DataPartitionError::Texture(e)
    }
}

pub fn use_intra_dc_vlc(intra_dc_vlc_thr: u8, running_qp: u32) -> bool {
    let threshold: u32 = match intra_dc_vlc_thr & 0b111 {
        0 => u32::MAX, // DC VLC for the entire VOP
        1 => 13,
        2 => 15,
        3 => 17,
        4 => 19,
        5 => 21,
        6 => 23,
        _ => 1, // 7: AC VLC for the entire VOP
    };
    running_qp < threshold
}
#[derive(Debug, Clone, PartialEq, Eq)]

pub struct DataPartitionedMb {
    pub not_coded: bool,
    pub mb_type: Option<DerivedMbType>,
    pub cbpc: u8,
    pub dquant_delta: Option<i8>,
    pub mcsel: Option<bool>,
    pub intra_dc: Option<[i32; 6]>,
}
#[derive(Debug, Clone, PartialEq, Eq)]

pub struct DataPartitionedTexHeader {
    pub ac_pred_flag: bool,
    pub cbpy: u8,
    pub dquant_delta: Option<i8>,
    pub intra_dc: Option<[i32; 6]>,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]

pub enum DpMbEvent {
    NotCoded,
    Intra,
    Gmc,
    Motion(DerivedMbType),
}
#[derive(Debug, Clone, PartialEq, Eq)]

pub struct DataPartitionedIVop {
    pub mbs: Vec<DataPartitionedMb>,
    pub tex_headers: Vec<DataPartitionedTexHeader>,
    pub texture_start_bit: usize,
}
#[derive(Debug, Clone, PartialEq, Eq)]

pub struct DataPartitionedPVop {
    pub mbs: Vec<DataPartitionedMb>,
    pub tex_headers: Vec<DataPartitionedTexHeader>,
    pub texture_start_bit: usize,
}
fn at_dc_marker(br: &BitReader<'_>) -> bool {
    br.remaining_bits() >= DC_MARKER_BITS
        && br.next_bits(DC_MARKER_BITS).map(|w| w == DC_MARKER) == Ok(true)
}
fn at_motion_marker(br: &BitReader<'_>) -> bool {
    br.remaining_bits() >= MOTION_MARKER_BITS
        && br.next_bits(MOTION_MARKER_BITS).map(|w| w == MOTION_MARKER) == Ok(true)
}
fn decode_intra_dc_six(br: &mut BitReader<'_>) -> Result<[i32; 6], DataPartitionError> {
    let mut dc = [0i32; 6];
    for slot in dc.iter_mut().take(4) {
        let d = decode_intra_dc(br, DcComponent::Luminance)?;
        *slot = d.differential;
    }
    for slot in dc.iter_mut().skip(4) {
        let d = decode_intra_dc(br, DcComponent::Chrominance)?;
        *slot = d.differential;
    }
    Ok(dc)
}

pub fn mb_block_layout(
    mb: &DataPartitionedMb,
    tex: &DataPartitionedTexHeader,
) -> crate::media::video_coding::mpeg4::rvlc_recovery::MbBlockLayout {
    use crate::media::video_coding::mpeg4::rvlc_recovery::MbBlockLayout;
    use crate::media::video_coding::mpeg4::texture::TcoefTable;
    if mb.not_coded {
        return MbBlockLayout::empty();
    }
    let is_intra = mb.mb_type.map(|t| t.is_intra()).unwrap_or(false);
    let table = if is_intra {
        TcoefTable::Intra
    } else {
        TcoefTable::Inter
    };
    let coded = crate::media::video_coding::mpeg4::block::pattern_code(tex.cbpy, mb.cbpc);
    let blocks: Vec<TcoefTable> = coded.iter().filter(|&&c| c).map(|_| table).collect();
    MbBlockLayout { blocks }
}

pub fn parse_data_partitioned_i_vop(
    br: &mut BitReader<'_>,
    mb_in_video_packet: usize,
    intra_dc_vlc_thr: u8,
    running_qp: u32,
    max_qp: u32,
) -> Result<DataPartitionedIVop, DataPartitionError> {
    let mut qp = running_qp;
    let mut mbs: Vec<DataPartitionedMb> = Vec::new();
    loop {
        if at_dc_marker(br) {
            break;
        }
        if mbs.len() >= mb_in_video_packet {
            return Err(DataPartitionError::MarkerNotFound { decoded: mbs.len() });
        }
        let (_len, raw, cbpc) = loop {
            let (len, raw, cbpc) = decode_mcbpc(br, MCBPC_I)?;
            if raw == 5 {
                continue;
            }
            break (len, raw, cbpc);
        };
        let mb_type = DerivedMbType::from_raw(raw).ok_or(DataPartitionError::Macroblock(
            MacroblockParseError::Truncated,
        ))?;
        let dquant_delta = if raw == 4 {
            let code = br.read_bits(2)? as u8;
            Some(crate::media::video_coding::mpeg4::macroblock::dquant_value(
                code,
            ))
        } else {
            None
        };
        if let Some(d) = dquant_delta {
            qp = (i64::from(qp) + i64::from(d)).clamp(1, i64::from(max_qp)) as u32;
        }
        let intra_dc = if use_intra_dc_vlc(intra_dc_vlc_thr, qp) {
            Some(decode_intra_dc_six(br)?)
        } else {
            None
        };
        mbs.push(DataPartitionedMb {
            not_coded: false,
            mb_type: Some(mb_type),
            cbpc,
            dquant_delta,
            mcsel: None,
            intra_dc,
        });
    }
    br.skip_bits(DC_MARKER_BITS)?;
    let mut tex_headers: Vec<DataPartitionedTexHeader> = Vec::with_capacity(mbs.len());
    for _ in 0..mbs.len() {
        let ac_pred_flag = br.read_bool()?;
        let (_clen, cbpy_intra, _cbpy_inter) = decode_cbpy4(br)?;
        tex_headers.push(DataPartitionedTexHeader {
            ac_pred_flag,
            cbpy: cbpy_intra,
            dquant_delta: None,
            intra_dc: None,
        });
    }
    let texture_start_bit = br.bit_position();
    Ok(DataPartitionedIVop {
        mbs,
        tex_headers,
        texture_start_bit,
    })
}

pub fn parse_data_partitioned_p_vop<F>(
    br: &mut BitReader<'_>,
    mb_in_video_packet: usize,
    is_s_gmc: bool,
    intra_dc_vlc_thr: u8,
    running_qp: u32,
    max_qp: u32,
    mut decode_motion: F,
) -> Result<DataPartitionedPVop, DataPartitionError>
where
    F: FnMut(&mut BitReader<'_>, DpMbEvent) -> Result<(), DataPartitionError>,
{
    let mut qp = running_qp;
    let mut mbs: Vec<DataPartitionedMb> = Vec::new();
    loop {
        if at_motion_marker(br) {
            break;
        }
        if mbs.len() >= mb_in_video_packet {
            return Err(DataPartitionError::MarkerNotFound { decoded: mbs.len() });
        }
        let not_coded = br.read_bool()?;
        if not_coded {
            decode_motion(br, DpMbEvent::NotCoded)?;
            mbs.push(DataPartitionedMb {
                not_coded: true,
                mb_type: None,
                cbpc: 0,
                dquant_delta: None,
                mcsel: if is_s_gmc { Some(true) } else { None },
                intra_dc: None,
            });
            continue;
        }
        let (_len, raw, cbpc) = loop {
            let (len, raw, cbpc) = decode_mcbpc(br, MCBPC_P)?;
            if raw == 5 {
                continue;
            }
            break (len, raw, cbpc);
        };
        let mb_type = DerivedMbType::from_raw(raw).ok_or(DataPartitionError::Macroblock(
            MacroblockParseError::Truncated,
        ))?;
        let mcsel = if is_s_gmc && raw < 2 {
            Some(br.read_bool()?)
        } else {
            None
        };
        let gmc_selected = mcsel == Some(true);
        let carries_motion = (!gmc_selected && raw < 2) || raw == 2;
        if carries_motion {
            decode_motion(br, DpMbEvent::Motion(mb_type))?;
        } else if gmc_selected {
            decode_motion(br, DpMbEvent::Gmc)?;
        } else {
            decode_motion(br, DpMbEvent::Intra)?;
        }
        mbs.push(DataPartitionedMb {
            not_coded: false,
            mb_type: Some(mb_type),
            cbpc,
            dquant_delta: None,
            mcsel,
            intra_dc: None,
        });
    }
    br.skip_bits(MOTION_MARKER_BITS)?;
    let mut tex_headers: Vec<DataPartitionedTexHeader> = Vec::with_capacity(mbs.len());
    for mb in &mbs {
        if mb.not_coded {
            tex_headers.push(DataPartitionedTexHeader {
                ac_pred_flag: false,
                cbpy: 0,
                dquant_delta: None,
                intra_dc: None,
            });
            continue;
        }
        let mb_type = mb.mb_type.expect("coded MB has a type");
        let raw = mb_type.as_u8();
        let ac_pred_flag = if raw >= 3 { br.read_bool()? } else { false };
        let (_clen, cbpy_intra, cbpy_inter) = decode_cbpy4(br)?;
        let cbpy = if raw >= 3 { cbpy_intra } else { cbpy_inter };
        let dquant_delta = if raw == 1 || raw == 4 {
            let code = br.read_bits(2)? as u8;
            Some(crate::media::video_coding::mpeg4::macroblock::dquant_value(
                code,
            ))
        } else {
            None
        };
        if let Some(d) = dquant_delta {
            qp = (i64::from(qp) + i64::from(d)).clamp(1, i64::from(max_qp)) as u32;
        }
        let intra_dc = if raw >= 3 && use_intra_dc_vlc(intra_dc_vlc_thr, qp) {
            Some(decode_intra_dc_six(br)?)
        } else {
            None
        };
        tex_headers.push(DataPartitionedTexHeader {
            ac_pred_flag,
            cbpy,
            dquant_delta,
            intra_dc,
        });
    }
    let texture_start_bit = br.bit_position();
    Ok(DataPartitionedPVop {
        mbs,
        tex_headers,
        texture_start_bit,
    })
}
