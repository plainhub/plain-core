// Adapted from oxideav-mpeg4video 0.1.12 for decoding (see SOURCE.json).
use crate::media::video_coding::mpeg4::bitreader::BitReader;
use crate::media::video_coding::mpeg4::block::{
    BlockAssemblyError, IntraMacroblock, MacroblockTextureContext, decode_b_vop_inter_macroblock,
    decode_inter_macroblock, decode_intra_block_full, intra_quant_matrix, nonintra_quant_matrix,
    pattern_code,
};
use crate::media::video_coding::mpeg4::bvop_mv::{
    BVopMbTexturedDecode, BVopMvDriver, BVopMvDriverError, BVopTextureParams, CoLocatedAnchor,
};
use crate::media::video_coding::mpeg4::data_partition::use_intra_dc_vlc;
use crate::media::video_coding::mpeg4::frame_decode::{PVopMbContent, SGmcMbContent};
use crate::media::video_coding::mpeg4::macroblock::{
    MacroblockParseError, parse_macroblock_header,
};
use crate::media::video_coding::mpeg4::motion::{
    AMV_PIXEL_COUNT, DirectCoLocatedMv, MotionVector, averaged_motion_vector,
};
use crate::media::video_coding::mpeg4::neighbour::{BlockNeighbour, IntraBlockGrid};
use crate::media::video_coding::mpeg4::pvop_mv::{MvDriver, PvopMbMotion, PvopMvError};
use crate::media::video_coding::mpeg4::reconstruct::{
    ReconstructedMacroblock, reconstruct_intra_macroblock,
};
use crate::media::video_coding::mpeg4::sprite::SpriteTrajectory;
use crate::media::video_coding::mpeg4::video_packet::{
    VideoPacketContext, VideoPacketHeader, VideoPacketParseError, consume_next_resync_marker,
    parse_video_packet_header, probe_resync_marker,
};
use crate::media::video_coding::mpeg4::vol::{SpriteEnable, SpriteWarpingAccuracy, VolHeader};
use crate::media::video_coding::mpeg4::vop::{VopCodingType, VopHeader};
use crate::media::video_coding::mpeg4::warp::WarpGeometry;
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum VopDecodeError {
    Unsupported(&'static str),
    Macroblock(MacroblockParseError),
    Motion(PvopMvError),
    Texture(BlockAssemblyError),
    BVop(BVopMvDriverError),
    VideoPacket(VideoPacketParseError),
    DataPartition(crate::media::video_coding::mpeg4::data_partition::DataPartitionError),
    VideoPacketSkip { packet_mb: u32, expected_mb: u32 },
}
impl core::fmt::Display for VopDecodeError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            VopDecodeError::Unsupported(name) => {
                write!(f, "vop decode: unsupported configuration '{name}'")
            }
            VopDecodeError::Macroblock(e) => write!(f, "vop decode: macroblock header: {e}"),
            VopDecodeError::Motion(e) => write!(f, "vop decode: motion: {e}"),
            VopDecodeError::Texture(e) => write!(f, "vop decode: texture: {e}"),
            VopDecodeError::BVop(e) => write!(f, "vop decode: b-vop macroblock: {e}"),
            VopDecodeError::VideoPacket(e) => write!(f, "vop decode: video_packet_header: {e}"),
            VopDecodeError::DataPartition(e) => write!(f, "vop decode: data partition: {e}"),
            VopDecodeError::VideoPacketSkip {
                packet_mb,
                expected_mb,
            } => write!(
                f,
                "vop decode: video packet resumes at macroblock {packet_mb} \
                 but {expected_mb} was expected"
            ),
        }
    }
}
impl std::error::Error for VopDecodeError {}
impl From<VideoPacketParseError> for VopDecodeError {
    fn from(e: VideoPacketParseError) -> Self {
        VopDecodeError::VideoPacket(e)
    }
}
impl From<MacroblockParseError> for VopDecodeError {
    fn from(e: MacroblockParseError) -> Self {
        VopDecodeError::Macroblock(e)
    }
}
impl From<PvopMvError> for VopDecodeError {
    fn from(e: PvopMvError) -> Self {
        VopDecodeError::Motion(e)
    }
}
impl From<BlockAssemblyError> for VopDecodeError {
    fn from(e: BlockAssemblyError) -> Self {
        VopDecodeError::Texture(e)
    }
}

pub fn vop_mb_dimensions(vol: &VolHeader) -> (usize, usize) {
    (
        (vol.width as usize).div_ceil(16),
        (vol.height as usize).div_ceil(16),
    )
}
fn check_vol_supported(vol: &VolHeader) -> Result<(), VopDecodeError> {
    if vol.video_object_layer_shape != 0 {
        return Err(VopDecodeError::Unsupported("non-rectangular shape"));
    }
    Ok(())
}
fn check_combined_syntax(vol: &VolHeader) -> Result<(), VopDecodeError> {
    if vol.data_partitioned {
        return Err(VopDecodeError::Unsupported("data_partitioned"));
    }
    Ok(())
}
fn check_progressive(vol: &VolHeader) -> Result<(), VopDecodeError> {
    if vol.interlaced {
        return Err(VopDecodeError::Unsupported("interlaced"));
    }
    Ok(())
}
use crate::media::video_coding::mpeg4::reconstruct::inverse_field_dct_luma;
fn header_forward_field_refs(
    header: &crate::media::video_coding::mpeg4::macroblock::MacroblockHeader,
) -> Option<(bool, bool)> {
    header
        .interlaced_info
        .as_ref()
        .and_then(|info| info.field_prediction)
        .and_then(|fp| fp.forward)
        .map(|(top, bottom)| (top.as_bit(), bottom.as_bit()))
}
fn header_field_dct(
    header: &crate::media::video_coding::mpeg4::macroblock::MacroblockHeader,
) -> bool {
    header
        .interlaced_info
        .as_ref()
        .and_then(|info| info.dct_type)
        .map(|d| {
            matches!(
                d,
                crate::media::video_coding::mpeg4::interlaced_information::DctType::Field
            )
        })
        .unwrap_or(false)
}
fn max_quantiser_scale(vol: &VolHeader) -> u32 {
    (1u32 << vol.quant_precision) - 1
}
fn video_packet_context(vol: &VolHeader, vop: &VopHeader) -> VideoPacketContext {
    VideoPacketContext {
        coding_type: vop.coding_type,
        fcode_fwd: vop.fcode_fwd,
        fcode_bwd: vop.fcode_bwd,
        quant_precision: vol.quant_precision,
        time_increment_resolution: vol.time_increment_resolution,
        video_object_layer_shape: vol.video_object_layer_shape,
        resync_marker_disable: vol.resync_marker_disable,
        newpred_enable: vol.newpred_enable,
        reduced_resolution_vop_enable: vol.reduced_resolution_vop_enable,
        sprite_gmc: matches!(vol.sprite_enable, SpriteEnable::Gmc),
        no_of_sprite_warping_points: vol.no_of_sprite_warping_points.unwrap_or(0),
        total_macroblocks: crate::media::video_coding::mpeg4::video_packet::total_macroblocks(
            u32::from(vol.width),
            u32::from(vol.height),
        ),
    }
}
fn video_packet_follows(br: &BitReader<'_>, ctx: &VideoPacketContext) -> bool {
    let mut probe = br.clone();
    if consume_next_resync_marker(&mut probe).is_err() {
        return false;
    }
    probe_resync_marker(&probe, ctx.coding_type, ctx.fcode_fwd, ctx.fcode_bwd)
}
fn enter_video_packet(
    br: &mut BitReader<'_>,
    ctx: &VideoPacketContext,
    expected_mb: u32,
) -> Result<VideoPacketHeader, VopDecodeError> {
    let header = parse_video_packet_header(br, ctx)?;
    if header.macroblock_number != expected_mb {
        return Err(VopDecodeError::VideoPacketSkip {
            packet_mb: header.macroblock_number,
            expected_mb,
        });
    }
    Ok(header)
}
fn apply_dquant(running_qp: u32, delta: Option<i8>, max_qp: u32) -> u32 {
    match delta {
        Some(d) => (running_qp as i64 + d as i64).clamp(1, max_qp as i64) as u32,
        None => running_qp,
    }
}

fn decode_intra_mb_with_grid(
    br: &mut BitReader<'_>,
    grid: &mut IntraBlockGrid,
    mb_row: usize,
    mb_col: usize,
    coded: [bool; 6],
    use_dc_vlc: bool,
    field_dct: bool,
    ctx: MacroblockTextureContext,
    quant_matrix: &[[u8; 8]; 8],
) -> Result<IntraMacroblock, VopDecodeError> {
    let mut blocks: [[[i32; 8]; 8]; 6] = [[[0i32; 8]; 8]; 6];
    for (i, block) in blocks.iter_mut().enumerate() {
        let predictors =
            grid.predictors_for(mb_row, mb_col, i, ctx.bits_per_pixel, ctx.quantiser_scale);
        let full =
            decode_intra_block_full(br, i, coded[i], use_dc_vlc, ctx, predictors, quant_matrix)?;
        grid.record(
            mb_row,
            mb_col,
            i,
            Some(BlockNeighbour::from_qf(
                &full.qf,
                full.dc,
                ctx.quantiser_scale,
            )),
        );
        *block = full.spatial;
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
    if field_dct {
        luma = inverse_field_dct_luma(&luma);
    }
    Ok(IntraMacroblock {
        luma,
        cb: blocks[4],
        cr: blocks[5],
    })
}

pub fn decode_i_vop_macroblocks(
    br: &mut BitReader<'_>,
    vol: &VolHeader,
    vop: &VopHeader,
) -> Result<Vec<ReconstructedMacroblock>, VopDecodeError> {
    check_vol_supported(vol)?;
    check_combined_syntax(vol)?;
    if !matches!(vop.coding_type, VopCodingType::I) {
        return Err(VopDecodeError::Unsupported("not an I-VOP"));
    }
    if !vop.coded {
        return Err(VopDecodeError::Unsupported("vop_coded == 0"));
    }
    let (mb_width, mb_height) = vop_mb_dimensions(vol);
    let bpp = u32::from(vol.bits_per_pixel);
    let max_qp = max_quantiser_scale(vol);
    let quant_matrix = intra_quant_matrix(vol);
    let vp_ctx = video_packet_context(vol, vop);
    let mut grid = IntraBlockGrid::new(mb_height, mb_width);
    let mut running_qp = u32::from(vop.quant).clamp(1, max_qp);
    let mut dc_thr = vop.intra_dc_vlc_thr;
    let mut out = Vec::with_capacity(mb_width * mb_height);
    for mb_row in 0..mb_height {
        for mb_col in 0..mb_width {
            let mb_index = (mb_row * mb_width + mb_col) as u32;
            if mb_index > 0 && !vol.resync_marker_disable && video_packet_follows(br, &vp_ctx) {
                let packet = enter_video_packet(br, &vp_ctx, mb_index)?;
                grid = IntraBlockGrid::new(mb_height, mb_width);
                running_qp = u32::from(packet.quant_scale).clamp(1, max_qp);
                if let Some(thr) = packet.intra_dc_vlc_thr {
                    dc_thr = thr;
                }
            }
            let header = parse_macroblock_header(br, VopCodingType::I, vol)?;
            running_qp = apply_dquant(running_qp, header.dquant_delta, max_qp);
            let use_dc_vlc = use_intra_dc_vlc(dc_thr, running_qp);
            let ctx = MacroblockTextureContext {
                quantiser_scale: running_qp,
                bits_per_pixel: bpp,
                quant_type: vol.quant_type,
                ac_pred_flag: header.ac_pred_flag,
                alternate_vertical_scan: vop.alternate_vertical_scan,
            };
            let coded = pattern_code(header.cbpy, header.cbpc);
            let mb = decode_intra_mb_with_grid(
                br,
                &mut grid,
                mb_row,
                mb_col,
                coded,
                use_dc_vlc,
                header_field_dct(&header),
                ctx,
                &quant_matrix,
            )?;
            out.push(reconstruct_intra_macroblock(&mb, bpp));
        }
    }
    Ok(out)
}

fn decode_intra_mb_partitioned(
    br: &mut BitReader<'_>,
    grid: &mut IntraBlockGrid,
    mb_row: usize,
    mb_col: usize,
    coded: [bool; 6],
    supplied_dc: Option<[i32; 6]>,
    reversible_vlc: bool,
    ctx: MacroblockTextureContext,
    quant_matrix: &[[u8; 8]; 8],
) -> Result<IntraMacroblock, VopDecodeError> {
    let mut blocks: [[[i32; 8]; 8]; 6] = [[[0i32; 8]; 8]; 6];
    for (i, block) in blocks.iter_mut().enumerate() {
        let predictors =
            grid.predictors_for(mb_row, mb_col, i, ctx.bits_per_pixel, ctx.quantiser_scale);
        let full = crate::media::video_coding::mpeg4::block::decode_intra_block_partitioned(
            br,
            i,
            coded[i],
            supplied_dc.map(|dc| dc[i]),
            reversible_vlc,
            ctx,
            predictors,
            quant_matrix,
        )?;
        grid.record(
            mb_row,
            mb_col,
            i,
            Some(BlockNeighbour::from_qf(
                &full.qf,
                full.dc,
                ctx.quantiser_scale,
            )),
        );
        *block = full.spatial;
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
    Ok(IntraMacroblock {
        luma,
        cb: blocks[4],
        cr: blocks[5],
    })
}
fn decode_inter_mb_partitioned(
    br: &mut BitReader<'_>,
    coded: [bool; 6],
    reversible_vlc: bool,
    ctx: MacroblockTextureContext,
    quant_matrix: &[[u8; 8]; 8],
) -> Result<crate::media::video_coding::mpeg4::block::InterMacroblock, VopDecodeError> {
    let mut blocks: [[[i32; 8]; 8]; 6] = [[[0i32; 8]; 8]; 6];
    for (i, block) in blocks.iter_mut().enumerate() {
        *block = crate::media::video_coding::mpeg4::block::decode_inter_block_partitioned(
            br,
            i,
            coded[i],
            reversible_vlc,
            ctx,
            quant_matrix,
        )?;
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
    Ok(crate::media::video_coding::mpeg4::block::InterMacroblock {
        luma,
        cb: blocks[4],
        cr: blocks[5],
    })
}
fn check_dp_supported(vol: &VolHeader) -> Result<(), VopDecodeError> {
    check_vol_supported(vol)?;
    if !vol.data_partitioned {
        return Err(VopDecodeError::Unsupported("not a data_partitioned VOL"));
    }
    if vol.interlaced {
        return Err(VopDecodeError::Unsupported("data_partitioned + interlaced"));
    }
    Ok(())
}

pub fn decode_i_vop_macroblocks_dp(
    br: &mut BitReader<'_>,
    vol: &VolHeader,
    vop: &VopHeader,
) -> Result<Vec<ReconstructedMacroblock>, VopDecodeError> {
    check_dp_supported(vol)?;
    if !matches!(vop.coding_type, VopCodingType::I) {
        return Err(VopDecodeError::Unsupported("not an I-VOP"));
    }
    if !vop.coded {
        return Err(VopDecodeError::Unsupported("vop_coded == 0"));
    }
    let (mb_width, mb_height) = vop_mb_dimensions(vol);
    let total = mb_width * mb_height;
    let bpp = u32::from(vol.bits_per_pixel);
    let max_qp = max_quantiser_scale(vol);
    let quant_matrix = intra_quant_matrix(vol);
    let vp_ctx = video_packet_context(vol, vop);
    let mut running_qp = u32::from(vop.quant).clamp(1, max_qp);
    let mut dc_thr = vop.intra_dc_vlc_thr;
    let mut out = Vec::with_capacity(total);
    let mut mb_index = 0usize;
    while mb_index < total {
        if mb_index > 0 {
            let packet = enter_video_packet(br, &vp_ctx, mb_index as u32)?;
            running_qp = u32::from(packet.quant_scale).clamp(1, max_qp);
            if let Some(thr) = packet.intra_dc_vlc_thr {
                dc_thr = thr;
            }
        }
        let mut grid = IntraBlockGrid::new(mb_height, mb_width);
        let parsed =
            crate::media::video_coding::mpeg4::data_partition::parse_data_partitioned_i_vop(
                br,
                total - mb_index,
                dc_thr,
                running_qp,
                max_qp,
            )
            .map_err(VopDecodeError::DataPartition)?;
        for (k, (mb, tex)) in parsed.mbs.iter().zip(parsed.tex_headers.iter()).enumerate() {
            let idx = mb_index + k;
            let (mb_row, mb_col) = (idx / mb_width, idx % mb_width);
            running_qp = apply_dquant(running_qp, mb.dquant_delta, max_qp);
            let ctx = MacroblockTextureContext {
                quantiser_scale: running_qp,
                bits_per_pixel: bpp,
                quant_type: vol.quant_type,
                ac_pred_flag: tex.ac_pred_flag,
                alternate_vertical_scan: vop.alternate_vertical_scan,
            };
            let coded = pattern_code(tex.cbpy, mb.cbpc);
            let imb = decode_intra_mb_partitioned(
                br,
                &mut grid,
                mb_row,
                mb_col,
                coded,
                mb.intra_dc,
                vol.reversible_vlc,
                ctx,
                &quant_matrix,
            )?;
            out.push(reconstruct_intra_macroblock(&imb, bpp));
        }
        mb_index += parsed.mbs.len();
    }
    Ok(out)
}

pub fn decode_p_vop_macroblocks_dp(
    br: &mut BitReader<'_>,
    vol: &VolHeader,
    vop: &VopHeader,
) -> Result<Vec<PVopMbContent>, VopDecodeError> {
    use crate::media::video_coding::mpeg4::data_partition::DpMbEvent;
    use crate::media::video_coding::mpeg4::macroblock::DerivedMbType;
    check_dp_supported(vol)?;
    if !matches!(vop.coding_type, VopCodingType::P) {
        return Err(VopDecodeError::Unsupported("not a P-VOP"));
    }
    if !vop.coded {
        return Err(VopDecodeError::Unsupported("vop_coded == 0"));
    }
    if !vol.obmc_disable {
        return Err(VopDecodeError::Unsupported("data_partitioned + obmc"));
    }
    let (mb_width, mb_height) = vop_mb_dimensions(vol);
    let total = mb_width * mb_height;
    let bpp = u32::from(vol.bits_per_pixel);
    let max_qp = max_quantiser_scale(vol);
    let intra_matrix = intra_quant_matrix(vol);
    let inter_matrix = nonintra_quant_matrix(vol);
    let vp_ctx = video_packet_context(vol, vop);
    let mut running_qp = u32::from(vop.quant).clamp(1, max_qp);
    let mut dc_thr = vop.intra_dc_vlc_thr;
    let mut out: Vec<PVopMbContent> = Vec::with_capacity(total);
    let mut mb_index = 0usize;
    while mb_index < total {
        if mb_index > 0 {
            let packet = enter_video_packet(br, &vp_ctx, mb_index as u32)?;
            running_qp = u32::from(packet.quant_scale).clamp(1, max_qp);
            if let Some(thr) = packet.intra_dc_vlc_thr {
                dc_thr = thr;
            }
        }
        let mut driver = MvDriver::new(mb_height, mb_width, vop.fcode_fwd);
        let mut grid = IntraBlockGrid::new(mb_height, mb_width);
        let base = mb_index;
        let mut motions: Vec<PvopMbMotion> = Vec::new();
        let parsed = crate::media::video_coding::mpeg4::data_partition::parse_data_partitioned_p_vop(
            br,
            total - base,
            false,
            dc_thr,
            running_qp,
            max_qp,
            |b, ev| {
                let idx = base + motions.len();
                let (row, col) = (idx / mb_width, idx % mb_width);
                let m = match ev {
                    DpMbEvent::NotCoded => driver.decode_macroblock(b, row, col, true, None),
                    DpMbEvent::Intra => {
                        driver.decode_macroblock(b, row, col, false, Some(DerivedMbType::Intra))
                    }
                    DpMbEvent::Motion(ty) => driver.decode_macroblock(b, row, col, false, Some(ty)),
                    DpMbEvent::Gmc => {
                        return Err(crate::media::video_coding::mpeg4::data_partition::DataPartitionError::Truncated);
                    }
                }
                .map_err(|_| crate::media::video_coding::mpeg4::data_partition::DataPartitionError::Truncated)?;
                motions.push(m);
                Ok(())
            },
        )
        .map_err(VopDecodeError::DataPartition)?;
        let qp_at_texture_start = running_qp;
        let texture_result: Result<Vec<PVopMbContent>, VopDecodeError> = (|| {
            let mut packet_out = Vec::with_capacity(parsed.mbs.len());
            for (k, (mb, tex)) in parsed.mbs.iter().zip(parsed.tex_headers.iter()).enumerate() {
                let idx = base + k;
                let (mb_row, mb_col) = (idx / mb_width, idx % mb_width);
                if mb.not_coded {
                    packet_out.push(PVopMbContent::Inter {
                        motion: motions[k],
                        residual: crate::media::video_coding::mpeg4::block::InterMacroblock::zero(),
                    });
                    continue;
                }
                running_qp = apply_dquant(running_qp, tex.dquant_delta, max_qp);
                let coded = pattern_code(tex.cbpy, mb.cbpc);
                let is_intra = mb.mb_type.map(|t| t.is_intra()).unwrap_or(false);
                if is_intra {
                    let ctx = MacroblockTextureContext {
                        quantiser_scale: running_qp,
                        bits_per_pixel: bpp,
                        quant_type: vol.quant_type,
                        ac_pred_flag: tex.ac_pred_flag,
                        alternate_vertical_scan: vop.alternate_vertical_scan,
                    };
                    let imb = decode_intra_mb_partitioned(
                        br,
                        &mut grid,
                        mb_row,
                        mb_col,
                        coded,
                        tex.intra_dc,
                        vol.reversible_vlc,
                        ctx,
                        &intra_matrix,
                    )?;
                    packet_out.push(PVopMbContent::Intra(reconstruct_intra_macroblock(
                        &imb, bpp,
                    )));
                } else {
                    let ctx = MacroblockTextureContext {
                        quantiser_scale: running_qp,
                        bits_per_pixel: bpp,
                        quant_type: vol.quant_type,
                        ac_pred_flag: false,
                        alternate_vertical_scan: vop.alternate_vertical_scan,
                    };
                    let residual = decode_inter_mb_partitioned(
                        br,
                        coded,
                        vol.reversible_vlc,
                        ctx,
                        &inter_matrix,
                    )?;
                    packet_out.push(PVopMbContent::Inter {
                        motion: motions[k],
                        residual,
                    });
                }
            }
            Ok(packet_out)
        })();
        match texture_result {
            Ok(packet_out) => out.extend(packet_out),
            Err(e) if vol.reversible_vlc => {
                out.extend(recover_dp_p_packet_texture(
                    br,
                    &parsed,
                    &motions,
                    vol,
                    vop,
                    qp_at_texture_start,
                    max_qp,
                    &inter_matrix,
                    &vp_ctx,
                )?);
                running_qp = qp_at_texture_start;
                let _ = e;
            }
            Err(e) => return Err(e),
        }
        mb_index += parsed.mbs.len();
    }
    Ok(out)
}

pub fn decode_s_gmc_vop_macroblocks_dp(
    br: &mut BitReader<'_>,
    vol: &VolHeader,
    vop: &VopHeader,
) -> Result<(Vec<SGmcMbContent>, WarpGeometry), VopDecodeError> {
    use crate::media::video_coding::mpeg4::data_partition::DpMbEvent;
    use crate::media::video_coding::mpeg4::macroblock::DerivedMbType;
    check_dp_supported(vol)?;
    if !matches!(vop.coding_type, VopCodingType::S) {
        return Err(VopDecodeError::Unsupported("not an S-VOP"));
    }
    if !matches!(vol.sprite_enable, SpriteEnable::Gmc) {
        return Err(VopDecodeError::Unsupported("sprite_enable != GMC"));
    }
    if !vop.coded {
        return Err(VopDecodeError::Unsupported("vop_coded == 0"));
    }
    if !vol.obmc_disable {
        return Err(VopDecodeError::Unsupported("data_partitioned + obmc"));
    }
    let stationary = SpriteTrajectory::stationary();
    let trajectory = vop.sprite_trajectory.as_ref().unwrap_or(&stationary);
    let accuracy = vol
        .sprite_warping_accuracy
        .unwrap_or(SpriteWarpingAccuracy::HalfPel);
    let geometry = WarpGeometry::decode(
        trajectory,
        u32::from(vol.width),
        u32::from(vol.height),
        accuracy,
    );
    #[derive(Clone, Copy)]
    enum SMotion {
        Gmc(MotionVector),
        Local(PvopMbMotion),
        Intra,
    }
    let (mb_width, mb_height) = vop_mb_dimensions(vol);
    let total = mb_width * mb_height;
    let bpp = u32::from(vol.bits_per_pixel);
    let max_qp = max_quantiser_scale(vol);
    let intra_matrix = intra_quant_matrix(vol);
    let inter_matrix = nonintra_quant_matrix(vol);
    let vp_ctx = video_packet_context(vol, vop);
    let mut running_qp = u32::from(vop.quant).clamp(1, max_qp);
    let mut dc_thr = vop.intra_dc_vlc_thr;
    let mut out: Vec<SGmcMbContent> = Vec::with_capacity(total);
    let mut mb_index = 0usize;
    while mb_index < total {
        if mb_index > 0 {
            let packet = enter_video_packet(br, &vp_ctx, mb_index as u32)?;
            running_qp = u32::from(packet.quant_scale).clamp(1, max_qp);
            if let Some(thr) = packet.intra_dc_vlc_thr {
                dc_thr = thr;
            }
        }
        let mut driver = MvDriver::new(mb_height, mb_width, vop.fcode_fwd);
        let mut grid = IntraBlockGrid::new(mb_height, mb_width);
        let base = mb_index;
        let mut motions: Vec<SMotion> = Vec::new();
        let mut amv_error: Option<VopDecodeError> = None;
        let parsed = crate::media::video_coding::mpeg4::data_partition::parse_data_partitioned_p_vop(
            br,
            total - base,
            true,
            dc_thr,
            running_qp,
            max_qp,
            |b, ev| {
                let idx = base + motions.len();
                let (row, col) = (idx / mb_width, idx % mb_width);
                let truncated = |_| crate::media::video_coding::mpeg4::data_partition::DataPartitionError::Truncated;
                let m = match ev {
                    DpMbEvent::NotCoded | DpMbEvent::Gmc => {
                        let amv = gmc_averaged_mv(
                            &geometry,
                            (col * 16) as i64,
                            (row * 16) as i64,
                            vol.quarter_sample,
                            vop.fcode_fwd,
                            false,
                        )
                        .map_err(|e| {
                            amv_error = Some(e);
                            crate::media::video_coding::mpeg4::data_partition::DataPartitionError::Truncated
                        })?;
                        driver
                            .record_gmc_macroblock(row, col, amv)
                            .map_err(truncated)?;
                        SMotion::Gmc(amv)
                    }
                    DpMbEvent::Intra => {
                        driver
                            .decode_macroblock(b, row, col, false, Some(DerivedMbType::Intra))
                            .map_err(truncated)?;
                        SMotion::Intra
                    }
                    DpMbEvent::Motion(ty) => SMotion::Local(
                        driver
                            .decode_macroblock(b, row, col, false, Some(ty))
                            .map_err(truncated)?,
                    ),
                };
                motions.push(m);
                Ok(())
            },
        )
        .map_err(|e| amv_error.take().unwrap_or(VopDecodeError::DataPartition(e)))?;
        let qp_at_texture_start = running_qp;
        let texture_result: Result<Vec<SGmcMbContent>, VopDecodeError> = (|| {
            let mut packet_out = Vec::with_capacity(parsed.mbs.len());
            for (k, (mb, tex)) in parsed.mbs.iter().zip(parsed.tex_headers.iter()).enumerate() {
                let idx = base + k;
                let (mb_row, mb_col) = (idx / mb_width, idx % mb_width);
                if mb.not_coded {
                    let SMotion::Gmc(amv) = motions[k] else {
                        unreachable!("not-coded S macroblocks record their AMV")
                    };
                    packet_out.push(SGmcMbContent::Gmc {
                        amv,
                        residual: crate::media::video_coding::mpeg4::block::InterMacroblock::zero(),
                    });
                    continue;
                }
                running_qp = apply_dquant(running_qp, tex.dquant_delta, max_qp);
                let coded = pattern_code(tex.cbpy, mb.cbpc);
                let ctx = MacroblockTextureContext {
                    quantiser_scale: running_qp,
                    bits_per_pixel: bpp,
                    quant_type: vol.quant_type,
                    ac_pred_flag: tex.ac_pred_flag,
                    alternate_vertical_scan: vop.alternate_vertical_scan,
                };
                match motions[k] {
                    SMotion::Intra => {
                        let imb = decode_intra_mb_partitioned(
                            br,
                            &mut grid,
                            mb_row,
                            mb_col,
                            coded,
                            tex.intra_dc,
                            vol.reversible_vlc,
                            ctx,
                            &intra_matrix,
                        )?;
                        packet_out.push(SGmcMbContent::Intra(reconstruct_intra_macroblock(
                            &imb, bpp,
                        )));
                    }
                    SMotion::Gmc(amv) => {
                        let residual = decode_inter_mb_partitioned(
                            br,
                            coded,
                            vol.reversible_vlc,
                            MacroblockTextureContext {
                                ac_pred_flag: false,
                                ..ctx
                            },
                            &inter_matrix,
                        )?;
                        packet_out.push(SGmcMbContent::Gmc { amv, residual });
                    }
                    SMotion::Local(motion) => {
                        let residual = decode_inter_mb_partitioned(
                            br,
                            coded,
                            vol.reversible_vlc,
                            MacroblockTextureContext {
                                ac_pred_flag: false,
                                ..ctx
                            },
                            &inter_matrix,
                        )?;
                        packet_out.push(SGmcMbContent::Local { motion, residual });
                    }
                }
            }
            Ok(packet_out)
        })();
        match texture_result {
            Ok(packet_out) => out.extend(packet_out),
            Err(_) if vol.reversible_vlc => {
                let placeholders: Vec<PvopMbMotion> = motions
                    .iter()
                    .map(|m| match m {
                        SMotion::Gmc(amv) => PvopMbMotion::OneMv(*amv),
                        SMotion::Local(motion) => *motion,
                        SMotion::Intra => PvopMbMotion::Intra,
                    })
                    .collect();
                let recovered = recover_dp_p_packet_texture(
                    br,
                    &parsed,
                    &placeholders,
                    vol,
                    vop,
                    qp_at_texture_start,
                    max_qp,
                    &inter_matrix,
                    &vp_ctx,
                )?;
                for (k, content) in recovered.into_iter().enumerate() {
                    let residual = match content {
                        PVopMbContent::Inter { residual, .. }
                        | PVopMbContent::FieldInter { residual, .. } => residual,
                        PVopMbContent::Intra(_) => {
                            crate::media::video_coding::mpeg4::block::InterMacroblock::zero()
                        }
                    };
                    out.push(match motions[k] {
                        SMotion::Gmc(amv) => SGmcMbContent::Gmc { amv, residual },
                        SMotion::Local(motion) => SGmcMbContent::Local { motion, residual },
                        SMotion::Intra => SGmcMbContent::Local {
                            motion: PvopMbMotion::Skipped,
                            residual:
                                crate::media::video_coding::mpeg4::block::InterMacroblock::zero(),
                        },
                    });
                }
                running_qp = qp_at_texture_start;
            }
            Err(e) => return Err(e),
        }
        mb_index += parsed.mbs.len();
    }
    Ok((out, geometry))
}

fn recover_dp_p_packet_texture(
    br: &mut BitReader<'_>,
    parsed: &crate::media::video_coding::mpeg4::data_partition::DataPartitionedPVop,
    motions: &[PvopMbMotion],
    vol: &VolHeader,
    vop: &VopHeader,
    qp_at_texture_start: u32,
    max_qp: u32,
    inter_matrix: &[[u8; 8]; 8],
    vp_ctx: &VideoPacketContext,
) -> Result<Vec<PVopMbContent>, VopDecodeError> {
    use crate::media::video_coding::mpeg4::data_partition::mb_block_layout;
    use crate::media::video_coding::mpeg4::rvlc_recovery::{
        recover_video_packet_dct, recovered_inter_macroblock, texture_region_end,
    };
    let data = br.data();
    let bpp = u32::from(vol.bits_per_pixel);
    let marker_zeros = usize::from(
        crate::media::video_coding::mpeg4::video_packet::resync_marker_length(
            vp_ctx.coding_type,
            vp_ctx.fcode_fwd,
            vp_ctx.fcode_bwd,
        ),
    ) - 1;
    let end_bit = texture_region_end(data, parsed.texture_start_bit, marker_zeros);
    let layouts: Vec<_> = parsed
        .mbs
        .iter()
        .zip(parsed.tex_headers.iter())
        .map(|(mb, tex)| mb_block_layout(mb, tex))
        .collect();
    let total = layouts.len();
    let is_intra =
        |i: usize| -> bool { parsed.mbs[i].mb_type.map(|t| t.is_intra()).unwrap_or(false) };
    let stitched: Vec<Option<crate::media::video_coding::mpeg4::rvlc_recovery::RecoveredMb>> =
        match recover_video_packet_dct(data, parsed.texture_start_bit, end_bit, &layouts) {
            Ok(recovery) => recovery.stitch(total, is_intra),
            Err(_) => vec![None; total],
        };
    let mut running_qp = qp_at_texture_start;
    let mut out = Vec::with_capacity(total);
    for (k, (mb, tex)) in parsed.mbs.iter().zip(parsed.tex_headers.iter()).enumerate() {
        if mb.not_coded {
            out.push(PVopMbContent::Inter {
                motion: motions[k],
                residual: crate::media::video_coding::mpeg4::block::InterMacroblock::zero(),
            });
            continue;
        }
        running_qp = apply_dquant(running_qp, tex.dquant_delta, max_qp);
        if is_intra(k) {
            out.push(PVopMbContent::Inter {
                motion: PvopMbMotion::Skipped,
                residual: crate::media::video_coding::mpeg4::block::InterMacroblock::zero(),
            });
            continue;
        }
        let coded = pattern_code(tex.cbpy, mb.cbpc);
        let ctx = MacroblockTextureContext {
            quantiser_scale: running_qp,
            bits_per_pixel: bpp,
            quant_type: vol.quant_type,
            ac_pred_flag: false,
            alternate_vertical_scan: vop.alternate_vertical_scan,
        };
        let residual = stitched[k]
            .as_ref()
            .and_then(|rec| recovered_inter_macroblock(rec, coded, ctx, inter_matrix))
            .unwrap_or_else(crate::media::video_coding::mpeg4::block::InterMacroblock::zero);
        out.push(PVopMbContent::Inter {
            motion: motions[k],
            residual,
        });
    }
    *br = BitReader::new(data);
    br.skip_bits(end_bit)
        .map_err(|_| VopDecodeError::Unsupported("recovery region end out of range"))?;
    Ok(out)
}

pub fn decode_p_vop_macroblocks(
    br: &mut BitReader<'_>,
    vol: &VolHeader,
    vop: &VopHeader,
) -> Result<Vec<PVopMbContent>, VopDecodeError> {
    check_vol_supported(vol)?;
    check_combined_syntax(vol)?;
    if vol.interlaced && !vol.obmc_disable {
        return Err(VopDecodeError::Unsupported("obmc + interlaced"));
    }
    if !matches!(vop.coding_type, VopCodingType::P) {
        return Err(VopDecodeError::Unsupported("not a P-VOP"));
    }
    if !vop.coded {
        return Err(VopDecodeError::Unsupported("vop_coded == 0"));
    }
    if !vol.obmc_disable && vol.quarter_sample {
        return Err(VopDecodeError::Unsupported("obmc + quarter_sample"));
    }
    let (mb_width, mb_height) = vop_mb_dimensions(vol);
    let bpp = u32::from(vol.bits_per_pixel);
    let max_qp = max_quantiser_scale(vol);
    let intra_matrix = intra_quant_matrix(vol);
    let inter_matrix = nonintra_quant_matrix(vol);
    let vp_ctx = video_packet_context(vol, vop);
    let mut intra_grid = IntraBlockGrid::new(mb_height, mb_width);
    let mut driver = MvDriver::new(mb_height, mb_width, vop.fcode_fwd);
    let mut running_qp = u32::from(vop.quant).clamp(1, max_qp);
    let mut dc_thr = vop.intra_dc_vlc_thr;
    let mut out = Vec::with_capacity(mb_width * mb_height);
    for mb_row in 0..mb_height {
        for mb_col in 0..mb_width {
            let mb_index = (mb_row * mb_width + mb_col) as u32;
            if mb_index > 0 && !vol.resync_marker_disable && video_packet_follows(br, &vp_ctx) {
                let packet = enter_video_packet(br, &vp_ctx, mb_index)?;
                intra_grid = IntraBlockGrid::new(mb_height, mb_width);
                driver = MvDriver::new(mb_height, mb_width, vop.fcode_fwd);
                running_qp = u32::from(packet.quant_scale).clamp(1, max_qp);
                if let Some(thr) = packet.intra_dc_vlc_thr {
                    dc_thr = thr;
                }
            }
            let header = parse_macroblock_header(br, VopCodingType::P, vol)?;
            if header.not_coded {
                let motion = driver.decode_macroblock(br, mb_row, mb_col, true, None)?;
                out.push(PVopMbContent::Inter {
                    motion,
                    residual: crate::media::video_coding::mpeg4::block::InterMacroblock::zero(),
                });
                continue;
            }
            running_qp = apply_dquant(running_qp, header.dquant_delta, max_qp);
            let ctx = MacroblockTextureContext {
                quantiser_scale: running_qp,
                bits_per_pixel: bpp,
                quant_type: vol.quant_type,
                ac_pred_flag: header.ac_pred_flag,
                alternate_vertical_scan: vop.alternate_vertical_scan,
            };
            let is_intra = header.mb_type.map(|t| t.is_intra()).unwrap_or(false);
            if is_intra {
                driver.decode_macroblock(br, mb_row, mb_col, false, header.mb_type)?;
                let use_dc_vlc = use_intra_dc_vlc(dc_thr, running_qp);
                let coded = pattern_code(header.cbpy, header.cbpc);
                let mb = decode_intra_mb_with_grid(
                    br,
                    &mut intra_grid,
                    mb_row,
                    mb_col,
                    coded,
                    use_dc_vlc,
                    header_field_dct(&header),
                    ctx,
                    &intra_matrix,
                )?;
                out.push(PVopMbContent::Intra(reconstruct_intra_macroblock(&mb, bpp)));
            } else if let Some((top_ref, bottom_ref)) = header_forward_field_refs(&header) {
                let mvs = driver.decode_field_macroblock(br, mb_row, mb_col)?;
                let mut residual = decode_inter_macroblock(br, &header, ctx, &inter_matrix)?;
                if header_field_dct(&header) {
                    residual.luma = inverse_field_dct_luma(&residual.luma);
                }
                out.push(PVopMbContent::FieldInter {
                    mvs,
                    top_field_ref: top_ref,
                    bottom_field_ref: bottom_ref,
                    residual,
                });
            } else {
                let motion = driver.decode_macroblock(br, mb_row, mb_col, false, header.mb_type)?;
                let mut residual = decode_inter_macroblock(br, &header, ctx, &inter_matrix)?;
                if header_field_dct(&header) {
                    residual.luma = inverse_field_dct_luma(&residual.luma);
                }
                out.push(PVopMbContent::Inter { motion, residual });
            }
        }
    }
    Ok(out)
}
fn co_located_from_motion(motion: PvopMbMotion) -> CoLocatedAnchor {
    match motion {
        PvopMbMotion::Skipped => {
            CoLocatedAnchor::uniform(true, DirectCoLocatedMv::TransparentOrAbsent)
        }
        PvopMbMotion::OneMv(mv) => CoLocatedAnchor::uniform(false, DirectCoLocatedMv::Mv(mv)),
        PvopMbMotion::FourMv(mvs) => CoLocatedAnchor {
            skipped: false,
            mvs: mvs.map(DirectCoLocatedMv::Mv),
        },
        PvopMbMotion::Intra => CoLocatedAnchor::default(),
    }
}

pub fn decode_b_vop_macroblocks(
    br: &mut BitReader<'_>,
    vol: &VolHeader,
    vop: &VopHeader,
    trb: i32,
    trd: i32,
    anchor_motion: Option<&[PvopMbMotion]>,
) -> Result<Vec<BVopMbTexturedDecode>, VopDecodeError> {
    check_vol_supported(vol)?;
    check_progressive(vol)?;
    if !matches!(vop.coding_type, VopCodingType::B) {
        return Err(VopDecodeError::Unsupported("not a B-VOP"));
    }
    if !vop.coded {
        return Err(VopDecodeError::Unsupported("vop_coded == 0"));
    }
    let (mb_width, mb_height) = vop_mb_dimensions(vol);
    let max_qp = max_quantiser_scale(vol);
    let mut driver = BVopMvDriver::new(mb_height, mb_width, vop.fcode_fwd, vop.fcode_bwd, trb, trd)
        .with_quarter_sample(vol.quarter_sample);
    let texture = BVopTextureParams {
        base_quantiser_scale: u32::from(vop.quant).clamp(1, max_qp),
        alternate_vertical_scan: vop.alternate_vertical_scan,
        max_quantiser_scale: max_qp,
        bits_per_pixel: u32::from(vol.bits_per_pixel),
        quant_type: vol.quant_type,
    };
    let vp_ctx = video_packet_context(vol, vop);
    let quant_matrix = nonintra_quant_matrix(vol);
    let mut quantiser_scale = texture.base_quantiser_scale;
    let mut out = Vec::with_capacity(mb_width * mb_height);
    for mb_row in 0..mb_height {
        driver.start_row();
        for mb_col in 0..mb_width {
            let mb_index = (mb_row * mb_width + mb_col) as u32;
            if mb_index > 0 && !vol.resync_marker_disable && video_packet_follows(br, &vp_ctx) {
                let mut probe = br.clone();
                let packet = parse_video_packet_header(&mut probe, &vp_ctx)?;
                let resume = packet.macroblock_number;
                let gap_all_skipped = (mb_index..resume).all(|i| {
                    anchor_motion
                        .map(|m| matches!(m[i as usize], PvopMbMotion::Skipped))
                        .unwrap_or(false)
                });
                if resume < mb_index || !gap_all_skipped {
                    return Err(VopDecodeError::VideoPacketSkip {
                        packet_mb: resume,
                        expected_mb: mb_index,
                    });
                }
                let consumed = probe.bit_position() - br.bit_position();
                br.skip_bits(consumed)
                    .map_err(|_| VopDecodeError::VideoPacket(VideoPacketParseError::Truncated))?;
                driver.start_row();
                quantiser_scale =
                    u32::from(packet.quant_scale).clamp(1, texture.max_quantiser_scale);
            }
            let co_motion = anchor_motion.map(|m| m[mb_row * mb_width + mb_col]);
            if matches!(co_motion, Some(PvopMbMotion::Skipped)) {
                out.push(forward_zero_b_mb());
                continue;
            }
            let anchor = co_motion.map(co_located_from_motion).unwrap_or_default();
            let motion = driver
                .decode_macroblock(
                    br,
                    vol,
                    vop.coding_type,
                    mb_row,
                    mb_col,
                    anchor.skipped,
                    anchor.mvs,
                )
                .map_err(VopDecodeError::BVop)?;
            if let Some(delta) = motion.dbquant_delta {
                let updated = i64::from(quantiser_scale) + i64::from(delta);
                quantiser_scale = updated.clamp(1, i64::from(texture.max_quantiser_scale)) as u32;
            }
            let ctx = MacroblockTextureContext {
                quantiser_scale,
                bits_per_pixel: texture.bits_per_pixel,
                quant_type: texture.quant_type,
                ac_pred_flag: false,
                alternate_vertical_scan: vop.alternate_vertical_scan,
            };
            let residual = decode_b_vop_inter_macroblock(br, motion.cbpb, ctx, &quant_matrix)
                .map_err(|e| VopDecodeError::BVop(BVopMvDriverError::Texture(e)))?;
            out.push(BVopMbTexturedDecode { motion, residual });
        }
    }
    Ok(out)
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]

pub enum AnchorMbMotion {
    Frame(PvopMbMotion),
    Field {
        mvs: crate::media::video_coding::mpeg4::field_motion::FieldMotionVectors,
        top_ref: bool,
        bottom_ref: bool,
    },
}
impl AnchorMbMotion {
    pub fn progressive(self) -> PvopMbMotion {
        match self {
            AnchorMbMotion::Frame(m) => m,
            AnchorMbMotion::Field { mvs, .. } => {
                PvopMbMotion::OneMv(crate::media::video_coding::mpeg4::motion::MotionVector {
                    x: crate::media::video_coding::mpeg4::field_motion::div2_round(
                        mvs.top.x + mvs.bottom.x,
                    ),
                    y: crate::media::video_coding::mpeg4::field_motion::div2_round(
                        mvs.top.y + mvs.bottom.y,
                    ),
                })
            }
        }
    }
}
fn interlaced_anchor_of(
    co: Option<AnchorMbMotion>,
    top_field_first: bool,
) -> crate::media::video_coding::mpeg4::bvop_mv::BVopInterlacedAnchor {
    use crate::media::video_coding::mpeg4::bvop_mv::{
        BVopInterlacedAnchor, ColocatedFutureFieldMvs,
    };
    use crate::media::video_coding::mpeg4::interlaced_information::FieldReference;
    match co {
        None => BVopInterlacedAnchor {
            progressive: CoLocatedAnchor::default(),
            future_field_mvs: None,
            top_field_first,
        },
        Some(AnchorMbMotion::Frame(m)) => BVopInterlacedAnchor {
            progressive: co_located_from_motion(m),
            future_field_mvs: None,
            top_field_first,
        },
        Some(
            field @ AnchorMbMotion::Field {
                mvs,
                top_ref,
                bottom_ref,
            },
        ) => BVopInterlacedAnchor {
            progressive: co_located_from_motion(field.progressive()),
            future_field_mvs: Some(ColocatedFutureFieldMvs::from_field_motion(
                mvs,
                FieldReference::from_bit(top_ref),
                FieldReference::from_bit(bottom_ref),
            )),
            top_field_first,
        },
    }
}

pub fn decode_b_vop_interlaced_macroblocks(
    br: &mut BitReader<'_>,
    vol: &VolHeader,
    vop: &VopHeader,
    trb: i32,
    trd: i32,
    anchor_motion: Option<&[AnchorMbMotion]>,
) -> Result<
    Vec<crate::media::video_coding::mpeg4::bvop_mv::BVopInterlacedTexturedDecode>,
    VopDecodeError,
> {
    use crate::media::video_coding::mpeg4::bvop_mv::BVopInterlacedTexturedDecode;
    check_vol_supported(vol)?;
    if !vol.interlaced {
        return Err(VopDecodeError::Unsupported("not an interlaced VOL"));
    }
    if !matches!(vop.coding_type, VopCodingType::B) {
        return Err(VopDecodeError::Unsupported("not a B-VOP"));
    }
    if !vop.coded {
        return Err(VopDecodeError::Unsupported("vop_coded == 0"));
    }
    let (mb_width, mb_height) = vop_mb_dimensions(vol);
    let max_qp = max_quantiser_scale(vol);
    let mut driver = BVopMvDriver::new(mb_height, mb_width, vop.fcode_fwd, vop.fcode_bwd, trb, trd)
        .with_quarter_sample(vol.quarter_sample);
    let quant_matrix = nonintra_quant_matrix(vol);
    let vp_ctx = video_packet_context(vol, vop);
    let mut quantiser_scale = u32::from(vop.quant).clamp(1, max_qp);
    let mut out = Vec::with_capacity(mb_width * mb_height);
    for mb_row in 0..mb_height {
        driver.start_row();
        for mb_col in 0..mb_width {
            let mb_index = mb_row * mb_width + mb_col;
            if mb_index > 0 && !vol.resync_marker_disable && video_packet_follows(br, &vp_ctx) {
                let mut probe = br.clone();
                let packet = parse_video_packet_header(&mut probe, &vp_ctx)?;
                let resume = packet.macroblock_number as usize;
                let gap_all_skipped = (mb_index..resume).all(|i| {
                    anchor_motion
                        .map(|m| matches!(m[i], AnchorMbMotion::Frame(PvopMbMotion::Skipped)))
                        .unwrap_or(false)
                });
                if resume < mb_index || !gap_all_skipped {
                    return Err(VopDecodeError::VideoPacketSkip {
                        packet_mb: resume as u32,
                        expected_mb: mb_index as u32,
                    });
                }
                let consumed = probe.bit_position() - br.bit_position();
                br.skip_bits(consumed)
                    .map_err(|_| VopDecodeError::VideoPacket(VideoPacketParseError::Truncated))?;
                driver.start_row();
                quantiser_scale = u32::from(packet.quant_scale).clamp(1, max_qp);
            }
            let co = anchor_motion.map(|m| m[mb_index]);
            if matches!(co, Some(AnchorMbMotion::Frame(PvopMbMotion::Skipped))) {
                let fz = forward_zero_b_mb();
                out.push(BVopInterlacedTexturedDecode {
                    motion:
                        crate::media::video_coding::mpeg4::bvop_mv::BVopInterlacedMb::Progressive(
                            fz.motion,
                        ),
                    residual: fz.residual,
                });
                continue;
            }
            let anchor = interlaced_anchor_of(co, vop.top_field_first);
            let (motion, field_dct) = driver
                .decode_interlaced_macroblock(br, vol, vop.coding_type, mb_row, mb_col, anchor)
                .map_err(VopDecodeError::BVop)?;
            if let Some(delta) = motion.dbquant_delta() {
                let updated = i64::from(quantiser_scale) + i64::from(delta);
                quantiser_scale = updated.clamp(1, i64::from(max_qp)) as u32;
            }
            let ctx = MacroblockTextureContext {
                quantiser_scale,
                bits_per_pixel: u32::from(vol.bits_per_pixel),
                quant_type: vol.quant_type,
                ac_pred_flag: false,
                alternate_vertical_scan: vop.alternate_vertical_scan,
            };
            let mut residual = decode_b_vop_inter_macroblock(br, motion.cbpb(), ctx, &quant_matrix)
                .map_err(|e| VopDecodeError::BVop(BVopMvDriverError::Texture(e)))?;
            if field_dct {
                residual.luma = inverse_field_dct_luma(&residual.luma);
            }
            out.push(BVopInterlacedTexturedDecode { motion, residual });
        }
    }
    Ok(out)
}
fn forward_zero_b_mb() -> BVopMbTexturedDecode {
    use crate::media::video_coding::mpeg4::bvop::BVopMbType;
    use crate::media::video_coding::mpeg4::bvop_mv::BVopMbDecode;
    use crate::media::video_coding::mpeg4::bvop_prediction::{BVopMvPair, BVopPredictionMode};
    let zero = MotionVector { x: 0, y: 0 };
    BVopMbTexturedDecode {
        motion: BVopMbDecode {
            mb_type: BVopMbType::Forward,
            prediction_mode: BVopPredictionMode::ForwardOnly,
            cbpb: None,
            dbquant_delta: None,
            mvs: [BVopMvPair {
                forward: zero,
                backward: zero,
            }; 4],
            forward_chroma_mv: zero,
            backward_chroma_mv: zero,
        },
        residual: crate::media::video_coding::mpeg4::block::InterMacroblock::zero(),
    }
}
pub(crate) fn gmc_averaged_mv(
    geometry: &WarpGeometry,
    mb_x: i64,
    mb_y: i64,
    quarter_sample: bool,
    vop_fcode: u8,
    ecosystem_compat: bool,
) -> Result<MotionVector, VopDecodeError> {
    let mut mvs_x = [0i64; AMV_PIXEL_COUNT];
    let mut mvs_y = [0i64; AMV_PIXEL_COUNT];
    for j in 0..16i64 {
        for i in 0..16i64 {
            let px = mb_x + i;
            let py = mb_y + j;
            let [f, g] = geometry.luma_fg(px, py);
            let idx = (j * 16 + i) as usize;
            mvs_x[idx] = f - geometry.s * px;
            mvs_y[idx] = g - geometry.s * py;
        }
    }
    let mut amv =
        averaged_motion_vector(&mvs_x, &mvs_y, geometry.s as u32, quarter_sample, vop_fcode)
            .map_err(|e| VopDecodeError::Motion(PvopMvError::Motion(e)))?;
    if ecosystem_compat && geometry.s == 2 && geometry.is_translation() {
        let f = 1i32 << (vop_fcode - 1);
        let (low, high) = (-32 * f, 32 * f - 1);
        if amv.x <= 0 {
            amv.x = (amv.x - 1).clamp(low, high);
        }
        if amv.y <= 0 {
            amv.y = (amv.y - 1).clamp(low, high);
        }
    }
    Ok(amv)
}

pub fn decode_s_gmc_vop_macroblocks(
    br: &mut BitReader<'_>,
    vol: &VolHeader,
    vop: &VopHeader,
) -> Result<(Vec<SGmcMbContent>, WarpGeometry), VopDecodeError> {
    check_vol_supported(vol)?;
    check_combined_syntax(vol)?;
    if !matches!(vop.coding_type, VopCodingType::S) {
        return Err(VopDecodeError::Unsupported("not an S-VOP"));
    }
    if !matches!(vol.sprite_enable, SpriteEnable::Gmc) {
        return Err(VopDecodeError::Unsupported("sprite_enable != GMC"));
    }
    if !vop.coded {
        return Err(VopDecodeError::Unsupported("vop_coded == 0"));
    }
    if !vol.obmc_disable {
        return Err(VopDecodeError::Unsupported("obmc"));
    }
    let stationary = SpriteTrajectory::stationary();
    let trajectory = vop.sprite_trajectory.as_ref().unwrap_or(&stationary);
    let accuracy = vol
        .sprite_warping_accuracy
        .unwrap_or(SpriteWarpingAccuracy::HalfPel);
    let geometry = WarpGeometry::decode(
        trajectory,
        u32::from(vol.width),
        u32::from(vol.height),
        accuracy,
    );
    let (mb_width, mb_height) = vop_mb_dimensions(vol);
    let bpp = u32::from(vol.bits_per_pixel);
    let max_qp = max_quantiser_scale(vol);
    let intra_matrix = intra_quant_matrix(vol);
    let inter_matrix = nonintra_quant_matrix(vol);
    let vp_ctx = video_packet_context(vol, vop);
    let mut intra_grid = IntraBlockGrid::new(mb_height, mb_width);
    let mut driver = MvDriver::new(mb_height, mb_width, vop.fcode_fwd);
    let mut running_qp = u32::from(vop.quant).clamp(1, max_qp);
    let mut dc_thr = vop.intra_dc_vlc_thr;
    let mut out = Vec::with_capacity(mb_width * mb_height);
    for mb_row in 0..mb_height {
        for mb_col in 0..mb_width {
            let mb_index = (mb_row * mb_width + mb_col) as u32;
            if mb_index > 0 && !vol.resync_marker_disable && video_packet_follows(br, &vp_ctx) {
                let packet = enter_video_packet(br, &vp_ctx, mb_index)?;
                intra_grid = IntraBlockGrid::new(mb_height, mb_width);
                driver = MvDriver::new(mb_height, mb_width, vop.fcode_fwd);
                running_qp = u32::from(packet.quant_scale).clamp(1, max_qp);
                if let Some(thr) = packet.intra_dc_vlc_thr {
                    dc_thr = thr;
                }
            }
            let header = parse_macroblock_header(br, VopCodingType::S, vol)?;
            let mb_x = (mb_col * 16) as i64;
            let mb_y = (mb_row * 16) as i64;
            if header.not_coded {
                let amv = gmc_averaged_mv(
                    &geometry,
                    mb_x,
                    mb_y,
                    vol.quarter_sample,
                    vop.fcode_fwd,
                    false,
                )?;
                driver.record_gmc_macroblock(mb_row, mb_col, amv)?;
                out.push(SGmcMbContent::Gmc {
                    amv,
                    residual: crate::media::video_coding::mpeg4::block::InterMacroblock::zero(),
                });
                continue;
            }
            running_qp = apply_dquant(running_qp, header.dquant_delta, max_qp);
            let ctx = MacroblockTextureContext {
                quantiser_scale: running_qp,
                bits_per_pixel: bpp,
                quant_type: vol.quant_type,
                ac_pred_flag: header.ac_pred_flag,
                alternate_vertical_scan: vop.alternate_vertical_scan,
            };
            let is_intra = header.mb_type.map(|t| t.is_intra()).unwrap_or(false);
            if is_intra {
                driver.decode_macroblock(br, mb_row, mb_col, false, header.mb_type)?;
                let use_dc_vlc = use_intra_dc_vlc(dc_thr, running_qp);
                let coded = pattern_code(header.cbpy, header.cbpc);
                let mb = decode_intra_mb_with_grid(
                    br,
                    &mut intra_grid,
                    mb_row,
                    mb_col,
                    coded,
                    use_dc_vlc,
                    header_field_dct(&header),
                    ctx,
                    &intra_matrix,
                )?;
                out.push(SGmcMbContent::Intra(reconstruct_intra_macroblock(&mb, bpp)));
            } else if header.mcsel == Some(true) {
                let amv = gmc_averaged_mv(
                    &geometry,
                    mb_x,
                    mb_y,
                    vol.quarter_sample,
                    vop.fcode_fwd,
                    false,
                )?;
                driver.record_gmc_macroblock(mb_row, mb_col, amv)?;
                let mut residual = decode_inter_macroblock(br, &header, ctx, &inter_matrix)?;
                if header_field_dct(&header) {
                    residual.luma = inverse_field_dct_luma(&residual.luma);
                }
                out.push(SGmcMbContent::Gmc { amv, residual });
            } else if let Some((top_ref, bottom_ref)) = header_forward_field_refs(&header) {
                let mvs = driver.decode_field_macroblock(br, mb_row, mb_col)?;
                let mut residual = decode_inter_macroblock(br, &header, ctx, &inter_matrix)?;
                if header_field_dct(&header) {
                    residual.luma = inverse_field_dct_luma(&residual.luma);
                }
                out.push(SGmcMbContent::FieldLocal {
                    mvs,
                    top_field_ref: top_ref,
                    bottom_field_ref: bottom_ref,
                    residual,
                });
            } else {
                let motion = driver.decode_macroblock(br, mb_row, mb_col, false, header.mb_type)?;
                let mut residual = decode_inter_macroblock(br, &header, ctx, &inter_matrix)?;
                if header_field_dct(&header) {
                    residual.luma = inverse_field_dct_luma(&residual.luma);
                }
                out.push(SGmcMbContent::Local { motion, residual });
            }
        }
    }
    Ok((out, geometry))
}
