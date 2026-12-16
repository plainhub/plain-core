// Adapted from oxideav-mpeg4video 0.1.12 for decoding (see SOURCE.json).
use crate::media::video_coding::mpeg4::bitreader::BitReader;
use crate::media::video_coding::mpeg4::inverse_quant::{
    InverseQuantContext, inverse_quant_method1, inverse_quant_method2,
};
use crate::media::video_coding::mpeg4::macroblock::{DerivedMbType, MacroblockHeader};
use crate::media::video_coding::mpeg4::predictor::{
    dc_scaler, predict_intra_ac_column, predict_intra_ac_row, predict_intra_dc, saturate_block,
    select_dc_direction,
};
use crate::media::video_coding::mpeg4::scan::{events_to_qfs, inverse_scan, select_scan_type};
use crate::media::video_coding::mpeg4::texture::{
    DcComponent, TcoefTable, TextureParseError, decode_ac_events, decode_intra_dc,
};
use crate::media::video_coding::mpeg4::vol::VolHeader;
#[rustfmt::skip]

pub const DEFAULT_INTRA_QUANT_MATRIX: [[u8; 8]; 8] = [
    [ 8, 17, 18, 19, 21, 23, 25, 27],
    [17, 18, 19, 21, 23, 25, 27, 28],
    [20, 21, 22, 23, 24, 26, 28, 30],
    [21, 22, 23, 24, 26, 28, 30, 32],
    [22, 23, 24, 26, 28, 30, 32, 35],
    [23, 24, 26, 28, 30, 32, 35, 38],
    [25, 26, 28, 30, 32, 35, 38, 41],
    [27, 28, 30, 32, 35, 38, 41, 45],
];
#[rustfmt::skip]

pub const DEFAULT_NONINTRA_QUANT_MATRIX: [[u8; 8]; 8] = [
    [16, 17, 18, 19, 20, 21, 22, 23],
    [17, 18, 19, 20, 21, 22, 23, 24],
    [18, 19, 20, 21, 22, 23, 24, 25],
    [19, 20, 21, 22, 23, 24, 26, 27],
    [20, 21, 22, 23, 25, 26, 27, 28],
    [21, 22, 23, 24, 26, 27, 28, 30],
    [22, 23, 24, 26, 27, 28, 30, 31],
    [23, 24, 25, 27, 28, 30, 31, 33],
];
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum BlockAssemblyError {
    NotInter,
    NotCoded,
    Texture(TextureParseError),
    InverseScan(crate::media::video_coding::mpeg4::scan::InverseScanError),
}
impl core::fmt::Display for BlockAssemblyError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            BlockAssemblyError::NotInter => {
                write!(f, "block(i) assembly requires an inter macroblock")
            }
            BlockAssemblyError::NotCoded => {
                write!(f, "macroblock is not_coded; no texture to assemble")
            }
            BlockAssemblyError::Texture(err) => {
                write!(f, "block(i) texture decode failed: {err}")
            }
            BlockAssemblyError::InverseScan(err) => {
                write!(f, "block(i) inverse scan failed: {err}")
            }
        }
    }
}
impl std::error::Error for BlockAssemblyError {}
impl From<TextureParseError> for BlockAssemblyError {
    fn from(err: TextureParseError) -> Self {
        BlockAssemblyError::Texture(err)
    }
}
impl From<crate::media::video_coding::mpeg4::scan::InverseScanError> for BlockAssemblyError {
    fn from(err: crate::media::video_coding::mpeg4::scan::InverseScanError) -> Self {
        BlockAssemblyError::InverseScan(err)
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]

pub struct BlockPredictors {
    pub fa_dc: i32,
    pub fb_dc: i32,
    pub fc_dc: i32,
    pub qp_a: u32,
    pub qp_c: u32,
    pub a_first_column: Option<[i32; 7]>,
    pub c_first_row: Option<[i32; 7]>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]

pub struct MacroblockTextureContext {
    pub quantiser_scale: u32,
    pub bits_per_pixel: u32,
    pub quant_type: bool,
    pub ac_pred_flag: bool,
    pub alternate_vertical_scan: bool,
}
#[derive(Debug, Clone, PartialEq, Eq)]

pub struct IntraMacroblock {
    pub luma: [[i32; 16]; 16],
    pub cb: [[i32; 8]; 8],
    pub cr: [[i32; 8]; 8],
}
#[derive(Debug, Clone, PartialEq, Eq)]

pub struct InterMacroblock {
    pub luma: [[i32; 16]; 16],
    pub cb: [[i32; 8]; 8],
    pub cr: [[i32; 8]; 8],
}
impl InterMacroblock {
    pub fn zero() -> Self {
        Self {
            luma: [[0i32; 16]; 16],
            cb: [[0i32; 8]; 8],
            cr: [[0i32; 8]; 8],
        }
    }
}

pub fn pattern_code(cbpy: u8, cbpc: u8) -> [bool; 6] {
    [
        cbpy & 0b1000 != 0, // block 0 — luma top-left
        cbpy & 0b0100 != 0, // block 1 — luma top-right
        cbpy & 0b0010 != 0, // block 2 — luma bottom-left
        cbpy & 0b0001 != 0, // block 3 — luma bottom-right
        cbpc & 0b10 != 0,   // block 4 — Cb
        cbpc & 0b01 != 0,   // block 5 — Cr
    ]
}

pub fn cbpb_pattern_code(cbpb: Option<u8>) -> [bool; 6] {
    let bits = cbpb.unwrap_or(0);
    [
        bits & 0b10_0000 != 0, // block 0 — luma top-left
        bits & 0b01_0000 != 0, // block 1 — luma top-right
        bits & 0b00_1000 != 0, // block 2 — luma bottom-left
        bits & 0b00_0100 != 0, // block 3 — luma bottom-right
        bits & 0b00_0010 != 0, // block 4 — Cb
        bits & 0b00_0001 != 0, // block 5 — Cr
    ]
}
#[inline]

pub fn block_component(i: usize) -> DcComponent {
    DcComponent::from_block_index(i)
}
#[derive(Debug, Clone, PartialEq, Eq)]

pub struct IntraBlockDecode {
    pub spatial: [[i32; 8]; 8],
    pub qf: [[i32; 8]; 8],
    pub dc: i32,
}

pub fn decode_intra_block_full(
    br: &mut BitReader<'_>,
    i: usize,
    coded: bool,
    use_intra_dc_vlc: bool,
    ctx: MacroblockTextureContext,
    predictors: BlockPredictors,
    quant_matrix: &[[u8; 8]; 8],
) -> Result<IntraBlockDecode, BlockAssemblyError> {
    let component = block_component(i);
    let intra_dc = if use_intra_dc_vlc {
        Some(decode_intra_dc(br, component)?.differential)
    } else {
        None
    };
    decode_intra_block_tail(br, coded, intra_dc, false, i, ctx, predictors, quant_matrix)
}

pub fn decode_intra_block_partitioned(
    br: &mut BitReader<'_>,
    i: usize,
    coded: bool,
    supplied_dc: Option<i32>,
    reversible_vlc: bool,
    ctx: MacroblockTextureContext,
    predictors: BlockPredictors,
    quant_matrix: &[[u8; 8]; 8],
) -> Result<IntraBlockDecode, BlockAssemblyError> {
    decode_intra_block_tail(
        br,
        coded,
        supplied_dc,
        reversible_vlc,
        i,
        ctx,
        predictors,
        quant_matrix,
    )
}

fn decode_intra_block_tail(
    br: &mut BitReader<'_>,
    coded: bool,
    intra_dc: Option<i32>,
    reversible_vlc: bool,
    i: usize,
    ctx: MacroblockTextureContext,
    predictors: BlockPredictors,
    quant_matrix: &[[u8; 8]; 8],
) -> Result<IntraBlockDecode, BlockAssemblyError> {
    let component = block_component(i);
    let events = if !coded {
        Vec::new()
    } else if reversible_vlc {
        crate::media::video_coding::mpeg4::texture::decode_ac_events_rvlc(br, TcoefTable::Intra)?
    } else {
        decode_ac_events(br, TcoefTable::Intra)?
    };
    let qfs = events_to_qfs(&events, intra_dc)?;
    let direction = select_dc_direction(predictors.fa_dc, predictors.fb_dc, predictors.fc_dc);
    let scan_type = if ctx.alternate_vertical_scan {
        crate::media::video_coding::mpeg4::scan::ScanType::AlternateVertical
    } else {
        select_scan_type(true, ctx.ac_pred_flag, direction)
    };
    let pqf = inverse_scan(&qfs, scan_type);
    let mut qf = [[0i32; 8]; 8];
    let scaler = dc_scaler(component, ctx.quantiser_scale);
    qf[0][0] = predict_intra_dc(
        pqf[0][0],
        direction,
        predictors.fa_dc,
        predictors.fc_dc,
        scaler,
    );
    for v in 0..8 {
        for u in 0..8 {
            if v == 0 && u == 0 {
                continue;
            }
            qf[v][u] = pqf[v][u];
        }
    }
    if ctx.ac_pred_flag {
        match direction {
            crate::media::video_coding::mpeg4::scan::DcPredictionDirection::FromLeft => {
                let mut pqfx_col = [0i32; 7];
                for v in 1..8 {
                    pqfx_col[v - 1] = pqf[v][0];
                }
                let col = predict_intra_ac_column(
                    pqfx_col,
                    predictors.a_first_column,
                    predictors.qp_a,
                    ctx.quantiser_scale,
                );
                for v in 1..8 {
                    qf[v][0] = col[v - 1];
                }
            }
            crate::media::video_coding::mpeg4::scan::DcPredictionDirection::FromAbove => {
                let mut pqfx_row = [0i32; 7];
                pqfx_row.copy_from_slice(&pqf[0][1..8]);
                let row = predict_intra_ac_row(
                    pqfx_row,
                    predictors.c_first_row,
                    predictors.qp_c,
                    ctx.quantiser_scale,
                );
                qf[0][1..8].copy_from_slice(&row);
            }
        }
    }
    saturate_block(&mut qf);
    let iq_ctx = InverseQuantContext {
        macroblock_intra: true,
        component,
        quantiser_scale: ctx.quantiser_scale,
        bits_per_pixel: ctx.bits_per_pixel,
        short_video_header: false,
    };
    let f = if ctx.quant_type {
        inverse_quant_method1(&qf, quant_matrix, iq_ctx)
    } else {
        inverse_quant_method2(&qf, iq_ctx)
    };
    let spatial = super::idct::idct_8x8(&f, ctx.bits_per_pixel);
    let hi = (1i32 << ctx.bits_per_pixel) - 1;
    let mut out = [[0i32; 8]; 8];
    for y in 0..8 {
        for x in 0..8 {
            out[y][x] = spatial[y][x].clamp(0, hi);
        }
    }
    Ok(IntraBlockDecode {
        spatial: out,
        qf,
        dc: f[0][0],
    })
}

pub fn intra_quant_matrix(vol: &VolHeader) -> [[u8; 8]; 8] {
    match vol.intra_quant_mat {
        Some(zigzag) => de_zigzag(&zigzag),
        None => DEFAULT_INTRA_QUANT_MATRIX,
    }
}

pub fn nonintra_quant_matrix(vol: &VolHeader) -> [[u8; 8]; 8] {
    match vol.nonintra_quant_mat {
        Some(zigzag) => de_zigzag(&zigzag),
        None => DEFAULT_NONINTRA_QUANT_MATRIX,
    }
}

pub fn de_zigzag(zigzag: &[u8; 64]) -> [[u8; 8]; 8] {
    const ZIGZAG: [[u8; 8]; 8] = [
        [0, 1, 5, 6, 14, 15, 27, 28],
        [2, 4, 7, 13, 16, 26, 29, 42],
        [3, 8, 12, 17, 25, 30, 41, 43],
        [9, 11, 18, 24, 31, 40, 44, 53],
        [10, 19, 23, 32, 39, 45, 52, 54],
        [20, 22, 33, 38, 46, 51, 55, 60],
        [21, 34, 37, 47, 50, 56, 59, 61],
        [35, 36, 48, 49, 57, 58, 62, 63],
    ];
    let mut raster = [[0u8; 8]; 8];
    for row in 0..8 {
        for col in 0..8 {
            raster[row][col] = zigzag[ZIGZAG[row][col] as usize];
        }
    }
    raster
}

pub fn decode_inter_block(
    br: &mut BitReader<'_>,
    i: usize,
    coded: bool,
    ctx: MacroblockTextureContext,
    quant_matrix: &[[u8; 8]; 8],
) -> Result<[[i32; 8]; 8], BlockAssemblyError> {
    let component = block_component(i);
    decode_inter_block_events(br, i, coded, false, ctx, quant_matrix, component)
}

pub fn decode_inter_block_partitioned(
    br: &mut BitReader<'_>,
    i: usize,
    coded: bool,
    reversible_vlc: bool,
    ctx: MacroblockTextureContext,
    quant_matrix: &[[u8; 8]; 8],
) -> Result<[[i32; 8]; 8], BlockAssemblyError> {
    let component = block_component(i);
    decode_inter_block_events(br, i, coded, reversible_vlc, ctx, quant_matrix, component)
}

fn decode_inter_block_events(
    br: &mut BitReader<'_>,
    i: usize,
    coded: bool,
    reversible_vlc: bool,
    ctx: MacroblockTextureContext,
    quant_matrix: &[[u8; 8]; 8],
    component: crate::media::video_coding::mpeg4::texture::DcComponent,
) -> Result<[[i32; 8]; 8], BlockAssemblyError> {
    let _ = i;
    if !coded {
        return Ok([[0i32; 8]; 8]);
    }
    let events = if reversible_vlc {
        crate::media::video_coding::mpeg4::texture::decode_ac_events_rvlc(br, TcoefTable::Inter)?
    } else {
        decode_ac_events(br, TcoefTable::Inter)?
    };
    inter_block_from_events(&events, ctx, quant_matrix, component)
}

pub fn inter_block_from_events(
    events: &[crate::media::video_coding::mpeg4::texture::AcEvent],
    ctx: MacroblockTextureContext,
    quant_matrix: &[[u8; 8]; 8],
    component: crate::media::video_coding::mpeg4::texture::DcComponent,
) -> Result<[[i32; 8]; 8], BlockAssemblyError> {
    let qfs = events_to_qfs(events, None)?;
    let inter_scan = if ctx.alternate_vertical_scan {
        crate::media::video_coding::mpeg4::scan::ScanType::AlternateVertical
    } else {
        crate::media::video_coding::mpeg4::scan::ScanType::Zigzag
    };
    let pqf = inverse_scan(&qfs, inter_scan);
    let mut qf = pqf;
    saturate_block(&mut qf);
    let iq_ctx = InverseQuantContext {
        macroblock_intra: false,
        component,
        quantiser_scale: ctx.quantiser_scale,
        bits_per_pixel: ctx.bits_per_pixel,
        short_video_header: false,
    };
    let f = if ctx.quant_type {
        inverse_quant_method1(&qf, quant_matrix, iq_ctx)
    } else {
        inverse_quant_method2(&qf, iq_ctx)
    };
    Ok(super::idct::idct_8x8(&f, ctx.bits_per_pixel))
}

pub fn decode_inter_macroblock(
    br: &mut BitReader<'_>,
    header: &MacroblockHeader,
    ctx: MacroblockTextureContext,
    quant_matrix: &[[u8; 8]; 8],
) -> Result<InterMacroblock, BlockAssemblyError> {
    if header.not_coded {
        return Err(BlockAssemblyError::NotCoded);
    }
    match header.mb_type {
        Some(DerivedMbType::Inter) | Some(DerivedMbType::InterQ) | Some(DerivedMbType::Inter4V) => {
        }
        _ => return Err(BlockAssemblyError::NotInter),
    }
    let coded = pattern_code(header.cbpy, header.cbpc);
    let mut blocks: [[[i32; 8]; 8]; 6] = [[[0i32; 8]; 8]; 6];
    for (i, block) in blocks.iter_mut().enumerate() {
        *block = decode_inter_block(br, i, coded[i], ctx, quant_matrix)?;
    }
    let mut luma = [[0i32; 16]; 16];
    const LUMA_OFFSETS: [(usize, usize); 4] = [(0, 0), (0, 8), (8, 0), (8, 8)];
    for (b, &(row_off, col_off)) in LUMA_OFFSETS.iter().enumerate() {
        for y in 0..8 {
            for x in 0..8 {
                luma[row_off + y][col_off + x] = blocks[b][y][x];
            }
        }
    }
    Ok(InterMacroblock {
        luma,
        cb: blocks[4],
        cr: blocks[5],
    })
}

pub fn decode_b_vop_inter_macroblock(
    br: &mut BitReader<'_>,
    cbpb: Option<u8>,
    ctx: MacroblockTextureContext,
    quant_matrix: &[[u8; 8]; 8],
) -> Result<InterMacroblock, BlockAssemblyError> {
    let coded = cbpb_pattern_code(cbpb);
    let mut blocks: [[[i32; 8]; 8]; 6] = [[[0i32; 8]; 8]; 6];
    for (i, block) in blocks.iter_mut().enumerate() {
        *block = decode_inter_block(br, i, coded[i], ctx, quant_matrix)?;
    }
    let mut luma = [[0i32; 16]; 16];
    const LUMA_OFFSETS: [(usize, usize); 4] = [(0, 0), (0, 8), (8, 0), (8, 8)];
    for (b, &(row_off, col_off)) in LUMA_OFFSETS.iter().enumerate() {
        for y in 0..8 {
            for x in 0..8 {
                luma[row_off + y][col_off + x] = blocks[b][y][x];
            }
        }
    }
    Ok(InterMacroblock {
        luma,
        cb: blocks[4],
        cr: blocks[5],
    })
}
