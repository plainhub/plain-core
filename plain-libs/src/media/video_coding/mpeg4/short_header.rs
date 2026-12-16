// Adapted from oxideav-mpeg4video 0.1.12 for decoding (see SOURCE.json).
use crate::media::video_coding::mpeg4::bitreader::{BitReader, BitReaderError};
use crate::media::video_coding::mpeg4::block::{
    InterMacroblock, IntraMacroblock, MacroblockTextureContext, inter_block_from_events,
    pattern_code,
};
use crate::media::video_coding::mpeg4::frame_decode::PVopMbContent;
use crate::media::video_coding::mpeg4::idct::idct_8x8;
use crate::media::video_coding::mpeg4::inverse_quant::{
    InverseQuantContext, inverse_quant_method2,
};
use crate::media::video_coding::mpeg4::macroblock::{
    DerivedMbType, MCBPC_I, MCBPC_P, decode_cbpy4, decode_mcbpc, dquant_value,
};
use crate::media::video_coding::mpeg4::motion::{
    MotionVector, MvMode, decode_motion_vector_delta, predict_motion_vector,
    reconstruct_motion_vector,
};
use crate::media::video_coding::mpeg4::mv_predictor_grid::MvGrid;
use crate::media::video_coding::mpeg4::pvop_mv::PvopMbMotion;
use crate::media::video_coding::mpeg4::reconstruct::{
    ReconstructedMacroblock, reconstruct_intra_macroblock,
};
use crate::media::video_coding::mpeg4::scan::{ScanType, events_to_qfs, inverse_scan};
use crate::media::video_coding::mpeg4::texture::{
    AcEvent, DcComponent, TcoefTable, TextureParseError, decode_ac_events_short_video_header,
};
use crate::media::video_coding::mpeg4::vop::VopCodingType;
pub const SHORT_VIDEO_START_MARKER: u32 = 0x20;
pub const GOB_RESYNC_MARKER: u32 = 1;
pub const SHORT_MARKER_BITS: usize = 22;
pub const GOB_MARKER_BITS: usize = 17;
pub fn is_short_header_picture_start(data: &[u8], pos: usize) -> bool {
    data.len() >= pos + 3 && data[pos] == 0 && data[pos + 1] == 0 && (data[pos + 2] & 0xFC) == 0x80
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SourceFormat {
    SubQcif,
    Qcif,
    Cif,
    Cif4,
    Cif16,
}
impl SourceFormat {
    pub fn from_code(code: u32) -> Option<Self> {
        match code {
            0b001 => Some(Self::SubQcif),
            0b010 => Some(Self::Qcif),
            0b011 => Some(Self::Cif),
            0b100 => Some(Self::Cif4),
            0b101 => Some(Self::Cif16),
            _ => None,
        }
    }
    pub fn dimensions(self) -> (u16, u16) {
        match self {
            Self::SubQcif => (128, 96),
            Self::Qcif => (176, 144),
            Self::Cif => (352, 288),
            Self::Cif4 => (704, 576),
            Self::Cif16 => (1408, 1152),
        }
    }
    pub fn macroblocks_per_gob(self) -> usize {
        match self {
            Self::SubQcif => 8,
            Self::Qcif => 11,
            Self::Cif => 22,
            Self::Cif4 => 88,
            Self::Cif16 => 352,
        }
    }
    pub fn gobs_per_picture(self) -> usize {
        match self {
            Self::SubQcif => 6,
            Self::Qcif => 9,
            Self::Cif | Self::Cif4 | Self::Cif16 => 18,
        }
    }
    pub fn mb_dimensions(self) -> (usize, usize) {
        let (w, h) = self.dimensions();
        (usize::from(w) / 16, usize::from(h) / 16)
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub struct ShortHeaderPicture {
    pub temporal_reference: u8,
    pub split_screen: bool,
    pub document_camera: bool,
    pub freeze_release: bool,
    pub source_format: SourceFormat,
    pub coding_type: VopCodingType,
    pub quant: u8,
}
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum ShortHeaderError {
    MissingStartMarker,
    BadFixedBits(&'static str),
    ReservedSourceFormat(u32),
    ZeroQuant,
    GobNumberMismatch { read: u32, expected: u32 },
    ZeroGobQuant,
    Inter4vForbidden,
    BadMbType(u8),
    ReservedIntraDc(u32),
    Truncated,
    Macroblock(crate::media::video_coding::mpeg4::macroblock::MacroblockParseError),
    Texture(TextureParseError),
    Motion(crate::media::video_coding::mpeg4::motion::MotionParseError),
    Block(crate::media::video_coding::mpeg4::block::BlockAssemblyError),
}
impl core::fmt::Display for ShortHeaderError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::MissingStartMarker => write!(f, "missing short_video_start_marker"),
            Self::BadFixedBits(what) => write!(f, "short header: bad fixed bits ({what})"),
            Self::ReservedSourceFormat(v) => write!(f, "short header: reserved source_format {v}"),
            Self::ZeroQuant => write!(f, "short header: vop_quant == 0"),
            Self::GobNumberMismatch { read, expected } => {
                write!(f, "short header: gob_number {read} (expected {expected})")
            }
            Self::ZeroGobQuant => write!(f, "short header: GOB quant_scale == 0"),
            Self::Inter4vForbidden => write!(f, "short header: inter4v macroblock"),
            Self::BadMbType(t) => write!(f, "short header: macroblock type {t} not allowed"),
            Self::ReservedIntraDc(v) => {
                write!(f, "short header: reserved intra_dc_coefficient {v}")
            }
            Self::Truncated => write!(f, "short header: truncated"),
            Self::Macroblock(e) => write!(f, "short header: {e}"),
            Self::Texture(e) => write!(f, "short header: {e}"),
            Self::Motion(e) => write!(f, "short header: {e}"),
            Self::Block(e) => write!(f, "short header: {e}"),
        }
    }
}
impl std::error::Error for ShortHeaderError {}
impl From<BitReaderError> for ShortHeaderError {
    fn from(_: BitReaderError) -> Self {
        Self::Truncated
    }
}
impl From<crate::media::video_coding::mpeg4::macroblock::MacroblockParseError>
    for ShortHeaderError
{
    fn from(e: crate::media::video_coding::mpeg4::macroblock::MacroblockParseError) -> Self {
        Self::Macroblock(e)
    }
}
impl From<TextureParseError> for ShortHeaderError {
    fn from(e: TextureParseError) -> Self {
        Self::Texture(e)
    }
}
impl From<crate::media::video_coding::mpeg4::motion::MotionParseError> for ShortHeaderError {
    fn from(e: crate::media::video_coding::mpeg4::motion::MotionParseError) -> Self {
        Self::Motion(e)
    }
}
impl From<crate::media::video_coding::mpeg4::block::BlockAssemblyError> for ShortHeaderError {
    fn from(e: crate::media::video_coding::mpeg4::block::BlockAssemblyError) -> Self {
        Self::Block(e)
    }
}
impl From<crate::media::video_coding::mpeg4::scan::InverseScanError> for ShortHeaderError {
    fn from(_: crate::media::video_coding::mpeg4::scan::InverseScanError) -> Self {
        Self::Block(crate::media::video_coding::mpeg4::block::BlockAssemblyError::NotCoded)
    }
}
pub fn parse_short_header_picture(
    br: &mut BitReader<'_>,
) -> Result<ShortHeaderPicture, ShortHeaderError> {
    if br.read_bits(SHORT_MARKER_BITS)? != SHORT_VIDEO_START_MARKER {
        return Err(ShortHeaderError::MissingStartMarker);
    }
    let temporal_reference = br.read_bits(8)? as u8;
    if !br.read_bool()? {
        return Err(ShortHeaderError::BadFixedBits("marker_bit"));
    }
    if br.read_bool()? {
        return Err(ShortHeaderError::BadFixedBits("zero_bit"));
    }
    let split_screen = br.read_bool()?;
    let document_camera = br.read_bool()?;
    let freeze_release = br.read_bool()?;
    let sf = br.read_bits(3)?;
    let source_format =
        SourceFormat::from_code(sf).ok_or(ShortHeaderError::ReservedSourceFormat(sf))?;
    let coding_type = if br.read_bool()? {
        VopCodingType::P
    } else {
        VopCodingType::I
    };
    if br.read_bits(4)? != 0 {
        return Err(ShortHeaderError::BadFixedBits("four_reserved_zero_bits"));
    }
    let quant = br.read_bits(5)? as u8;
    if quant == 0 {
        return Err(ShortHeaderError::ZeroQuant);
    }
    if br.read_bool()? {
        return Err(ShortHeaderError::BadFixedBits("zero_bit after vop_quant"));
    }
    while br.read_bool()? {
        br.skip_bits(8)?;
    }
    Ok(ShortHeaderPicture {
        temporal_reference,
        split_screen,
        document_camera,
        freeze_release,
        source_format,
        coding_type,
        quant,
    })
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct ShortMbHeader {
    not_coded: bool,
    mb_type: DerivedMbType,
    cbpc: u8,
    cbpy: u8,
    dquant: Option<i8>,
}
fn parse_short_mb_header(
    br: &mut BitReader<'_>,
    coding_type: VopCodingType,
) -> Result<ShortMbHeader, ShortHeaderError> {
    let is_p = matches!(coding_type, VopCodingType::P);
    loop {
        if is_p && br.read_bool()? {
            return Ok(ShortMbHeader {
                not_coded: true,
                mb_type: DerivedMbType::Inter,
                cbpc: 0,
                cbpy: 0,
                dquant: None,
            });
        }
        let (_len, raw, cbpc) = decode_mcbpc(br, if is_p { MCBPC_P } else { MCBPC_I })?;
        if raw == 5 {
            continue; // stuffing
        }
        if raw == 2 {
            return Err(ShortHeaderError::Inter4vForbidden);
        }
        let mb_type = DerivedMbType::from_raw(raw).ok_or(ShortHeaderError::BadMbType(raw))?;
        let (_clen, cbpy_intra, cbpy_inter) = decode_cbpy4(br)?;
        let cbpy = if mb_type.is_intra() {
            cbpy_intra
        } else {
            cbpy_inter
        };
        let dquant = if mb_type.has_dquant() {
            Some(dquant_value(br.read_bits(2)? as u8))
        } else {
            None
        };
        return Ok(ShortMbHeader {
            not_coded: false,
            mb_type,
            cbpc,
            cbpy,
            dquant,
        });
    }
}
fn read_intra_dc(br: &mut BitReader<'_>) -> Result<i32, ShortHeaderError> {
    let raw = br.read_bits(8)?;
    match raw {
        0 | 128 => Err(ShortHeaderError::ReservedIntraDc(raw)),
        255 => Ok(128),
        v => Ok(v as i32),
    }
}
fn intra_block(
    dc: i32,
    events: &[AcEvent],
    qp: u32,
    component: DcComponent,
) -> Result<[[i32; 8]; 8], ShortHeaderError> {
    let qfs = events_to_qfs(events, Some(dc))?;
    let qf = inverse_scan(&qfs, ScanType::Zigzag);
    let f = inverse_quant_method2(
        &qf,
        InverseQuantContext {
            macroblock_intra: true,
            component,
            quantiser_scale: qp,
            bits_per_pixel: 8,
            short_video_header: true,
        },
    );
    Ok(idct_8x8(&f, 8))
}
pub fn decode_short_header_macroblocks(
    br: &mut BitReader<'_>,
    pic: &ShortHeaderPicture,
) -> Result<Vec<PVopMbContent>, ShortHeaderError> {
    let sf = pic.source_format;
    let (mb_width, mb_height) = sf.mb_dimensions();
    let per_gob = sf.macroblocks_per_gob();
    let gobs = sf.gobs_per_picture();
    debug_assert_eq!(per_gob * gobs, mb_width * mb_height);
    let is_p = matches!(pic.coding_type, VopCodingType::P);
    let mut grid = MvGrid::new(mb_height, mb_width);
    let mut running_qp = u32::from(pic.quant);
    let mut out = Vec::with_capacity(mb_width * mb_height);
    let no_matrix = [[0u8; 8]; 8];
    for gob in 0..gobs {
        if gob != 0 {
            let mut probe = br.clone();
            probe.align_to_byte();
            let aligned_marker = probe.remaining_bits() >= GOB_MARKER_BITS
                && probe.next_bits(GOB_MARKER_BITS)? == GOB_RESYNC_MARKER;
            let unaligned_marker = br.remaining_bits() >= GOB_MARKER_BITS
                && br.next_bits(GOB_MARKER_BITS)? == GOB_RESYNC_MARKER;
            if aligned_marker || unaligned_marker {
                if !unaligned_marker {
                    br.align_to_byte();
                }
                br.skip_bits(GOB_MARKER_BITS)?;
                let gob_number = br.read_bits(5)?;
                if gob_number as usize != gob {
                    return Err(ShortHeaderError::GobNumberMismatch {
                        read: gob_number,
                        expected: gob as u32,
                    });
                }
                let _gob_frame_id = br.read_bits(2)?;
                let quant_scale = br.read_bits(5)?;
                if quant_scale == 0 {
                    return Err(ShortHeaderError::ZeroGobQuant);
                }
                running_qp = quant_scale;
                let first_row = (gob * per_gob) / mb_width;
                for r in 0..first_row {
                    for c in 0..mb_width {
                        grid.record_absent(r, c).expect("grid coordinates in range");
                    }
                }
            }
        }
        for k in 0..per_gob {
            let idx = gob * per_gob + k;
            let (mb_row, mb_col) = (idx / mb_width, idx % mb_width);
            let header = parse_short_mb_header(br, pic.coding_type)?;
            if header.not_coded {
                grid.record_one_mv(mb_row, mb_col, MotionVector { x: 0, y: 0 })
                    .expect("grid coordinates in range");
                out.push(PVopMbContent::Inter {
                    motion: PvopMbMotion::Skipped,
                    residual: InterMacroblock::zero(),
                });
                continue;
            }
            if !is_p && !header.mb_type.is_intra() {
                return Err(ShortHeaderError::BadMbType(header.mb_type.as_u8()));
            }
            if let Some(d) = header.dquant {
                running_qp = (running_qp as i64 + i64::from(d)).clamp(1, 31) as u32;
            }
            let coded = pattern_code(header.cbpy, header.cbpc);
            if header.mb_type.is_intra() {
                grid.record_one_mv(mb_row, mb_col, MotionVector { x: 0, y: 0 })
                    .expect("grid coordinates in range");
                let mut blocks = [[[0i32; 8]; 8]; 6];
                for (i, block) in blocks.iter_mut().enumerate() {
                    let dc = read_intra_dc(br)?;
                    let events = if coded[i] {
                        decode_ac_events_short_video_header(br, TcoefTable::Inter)?
                    } else {
                        Vec::new()
                    };
                    *block =
                        intra_block(dc, &events, running_qp, DcComponent::from_block_index(i))?;
                }
                let mut luma = [[0i32; 16]; 16];
                for (b, &(row_off, col_off)) in [(0usize, 0usize), (0, 8), (8, 0), (8, 8)]
                    .iter()
                    .enumerate()
                {
                    for y in 0..8 {
                        luma[row_off + y][col_off..col_off + 8].copy_from_slice(&blocks[b][y]);
                    }
                }
                let mb = IntraMacroblock {
                    luma,
                    cb: blocks[4],
                    cr: blocks[5],
                };
                out.push(PVopMbContent::Intra(reconstruct_intra_macroblock(&mb, 8)));
            } else {
                let candidates = grid
                    .predictor_candidates(mb_row, mb_col, 0)
                    .expect("grid coordinates in range");
                let predictor = predict_motion_vector(candidates);
                let delta = decode_motion_vector_delta(br, MvMode::Forward, 1)?;
                let mv = reconstruct_motion_vector(delta, predictor.x, predictor.y, 1)?;
                grid.record_one_mv(mb_row, mb_col, mv)
                    .expect("grid coordinates in range");
                let ctx = MacroblockTextureContext {
                    quantiser_scale: running_qp,
                    bits_per_pixel: 8,
                    quant_type: false,
                    ac_pred_flag: false,
                    alternate_vertical_scan: false,
                };
                let mut residual = InterMacroblock::zero();
                for (i, &is_coded) in coded.iter().enumerate() {
                    if !is_coded {
                        continue;
                    }
                    let events = decode_ac_events_short_video_header(br, TcoefTable::Inter)?;
                    let block = inter_block_from_events(
                        &events,
                        ctx,
                        &no_matrix,
                        DcComponent::from_block_index(i),
                    )?;
                    match i {
                        0..=3 => {
                            let (row_off, col_off) = (8 * (i / 2), 8 * (i % 2));
                            for (y, row) in block.iter().enumerate() {
                                residual.luma[row_off + y][col_off..col_off + 8]
                                    .copy_from_slice(row);
                            }
                        }
                        4 => residual.cb = block,
                        _ => residual.cr = block,
                    }
                }
                out.push(PVopMbContent::Inter {
                    motion: PvopMbMotion::OneMv(mv),
                    residual,
                });
            }
        }
    }
    Ok(out)
}
pub fn intra_macroblocks(entries: &[PVopMbContent]) -> Option<Vec<ReconstructedMacroblock>> {
    entries
        .iter()
        .map(|e| match e {
            PVopMbContent::Intra(mb) => Some(mb.clone()),
            _ => None,
        })
        .collect()
}
