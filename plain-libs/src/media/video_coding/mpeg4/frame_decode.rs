// Adapted from oxideav-mpeg4video 0.1.12 for decoding (see SOURCE.json).
use crate::media::video_coding::mpeg4::block::InterMacroblock;
use crate::media::video_coding::mpeg4::bvop_mv::{BVopAnchorPlanes, BVopMbTexturedDecode};
use crate::media::video_coding::mpeg4::bvop_prediction::BVopSampleMode;
use crate::media::video_coding::mpeg4::framestore::{DecodedFrame, FrameStore, FrameStoreError};
use crate::media::video_coding::mpeg4::pvop_mv::{
    PvopMbMotion, predict_inter_macroblock, reconstruct_pvop_macroblock,
};
use crate::media::video_coding::mpeg4::reconstruct::{
    ReconstructedMacroblock, reconstruct_inter_macroblock,
};
use crate::media::video_coding::mpeg4::s_gmc_recon::{
    GmcReferencePlanes, gmc_prediction_macroblock,
};
use crate::media::video_coding::mpeg4::sample::Sample;
use crate::media::video_coding::mpeg4::vop::VopCodingType;
use crate::media::video_coding::mpeg4::warp::WarpGeometry;
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum FrameDecodeError {
    MissingReference,
    FrameStore(FrameStoreError),
    MacroblockCountMismatch { supplied: usize, expected: usize },
    InterPredictionFailed { mb_col: usize, mb_row: usize },
}
impl From<FrameStoreError> for FrameDecodeError {
    fn from(e: FrameStoreError) -> Self {
        FrameDecodeError::FrameStore(e)
    }
}
#[derive(Debug, Clone, PartialEq)]

pub enum PVopMbContent {
    Inter {
        motion: PvopMbMotion,
        residual: InterMacroblock,
    },
    FieldInter {
        mvs: crate::media::video_coding::mpeg4::field_motion::FieldMotionVectors,
        top_field_ref: bool,
        bottom_field_ref: bool,
        residual: InterMacroblock,
    },
    Intra(ReconstructedMacroblock),
}

pub fn assemble_p_vop_frame(
    store: &FrameStore,
    mb_width: usize,
    mb_height: usize,
    entries: &[PVopMbContent],
    vop_rounding_type: u8,
    sample_mode: BVopSampleMode,
    bits_per_pixel: u32,
) -> Result<DecodedFrame, FrameDecodeError> {
    if bits_per_pixel > 8 {
        assemble_p_vop_frame_in::<u16>(
            store,
            mb_width,
            mb_height,
            entries,
            vop_rounding_type,
            sample_mode,
            bits_per_pixel,
        )
    } else {
        assemble_p_vop_frame_in::<u8>(
            store,
            mb_width,
            mb_height,
            entries,
            vop_rounding_type,
            sample_mode,
            bits_per_pixel,
        )
    }
}

fn assemble_p_vop_frame_in<S: Sample>(
    store: &FrameStore,
    mb_width: usize,
    mb_height: usize,
    entries: &[PVopMbContent],
    vop_rounding_type: u8,
    sample_mode: BVopSampleMode,
    bits_per_pixel: u32,
) -> Result<DecodedFrame, FrameDecodeError> {
    let expected = mb_width * mb_height;
    if entries.len() != expected {
        return Err(FrameDecodeError::MacroblockCountMismatch {
            supplied: entries.len(),
            expected,
        });
    }
    let reference = store
        .p_vop_reference()
        .ok_or(FrameDecodeError::MissingReference)?;
    let [luma_ref, cb_ref, cr_ref] = reference
        .references_as::<S>()
        .ok_or(FrameDecodeError::MissingReference)?;
    let mut frame = DecodedFrame::with_bit_depth(
        mb_width * 16,
        mb_height * 16,
        VopCodingType::P,
        bits_per_pixel,
    )?;
    assemble_macroblocks(&mut frame, entries.len(), mb_width, |idx| {
        let entry = &entries[idx];
        let mb_col = idx % mb_width;
        let mb_row = idx / mb_width;
        Ok(match entry {
            PVopMbContent::Inter { motion, residual } => reconstruct_pvop_macroblock(
                *motion,
                &luma_ref,
                &cb_ref,
                &cr_ref,
                residual,
                (mb_col * 16) as i32,
                (mb_row * 16) as i32,
                vop_rounding_type,
                sample_mode,
                bits_per_pixel,
            )
            .ok_or(FrameDecodeError::InterPredictionFailed { mb_col, mb_row })?,
            PVopMbContent::FieldInter {
                mvs,
                top_field_ref,
                bottom_field_ref,
                residual,
            } => {
                let prediction = match sample_mode {
                    BVopSampleMode::HalfPel => {
                        crate::media::video_coding::mpeg4::field_motion::field_motion_compensate_one_reference(
                            &luma_ref,
                            &cb_ref,
                            &cr_ref,
                            *mvs,
                            *top_field_ref,
                            *bottom_field_ref,
                            (mb_col * 16) as i32,
                            (mb_row * 16) as i32,
                            vop_rounding_type,
                        )
                    }
                    BVopSampleMode::QuarterPel { bits_per_pixel } => {
                        crate::media::video_coding::mpeg4::field_motion::field_motion_compensate_one_reference_qpel(
                            &luma_ref,
                            &cb_ref,
                            &cr_ref,
                            *mvs,
                            *top_field_ref,
                            *bottom_field_ref,
                            (mb_col * 16) as i32,
                            (mb_row * 16) as i32,
                            vop_rounding_type,
                            bits_per_pixel,
                        )
                    }
                };
                reconstruct_inter_macroblock(&prediction, residual, bits_per_pixel)
            }
            PVopMbContent::Intra(mb) => mb.clone(),
        })
    })?;
    Ok(frame)
}
fn assemble_macroblocks<F>(
    frame: &mut DecodedFrame,
    count: usize,
    mb_width: usize,
    reconstruct: F,
) -> Result<(), FrameDecodeError>
where
    F: Fn(usize) -> Result<ReconstructedMacroblock, FrameDecodeError> + Sync,
{
    for index in 0..count {
        let mb = reconstruct(index)?;
        frame.blit_macroblock(index % mb_width, index / mb_width, &mb)?;
    }
    Ok(())
}
#[derive(Debug, Clone, Copy)]
enum ObmcBlockState {
    Intra,
    NotCoded,
    Mv(crate::media::video_coding::mpeg4::motion::MotionVector),
}
fn obmc_block_field(entries: &[PVopMbContent], mb_width: usize) -> Vec<ObmcBlockState> {
    let mut field = vec![ObmcBlockState::NotCoded; entries.len() * 4];
    let bw = 2 * mb_width;
    for (idx, entry) in entries.iter().enumerate() {
        let mb_col = idx % mb_width;
        let mb_row = idx / mb_width;
        for b in 0..4usize {
            let bx = 2 * mb_col + (b & 1);
            let by = 2 * mb_row + (b >> 1);
            field[by * bw + bx] = match entry {
                PVopMbContent::Intra(_) => ObmcBlockState::Intra,
                PVopMbContent::FieldInter { mvs, .. } => {
                    ObmcBlockState::Mv(crate::media::video_coding::mpeg4::motion::MotionVector {
                        x: crate::media::video_coding::mpeg4::field_motion::div2_round(
                            mvs.top.x + mvs.bottom.x,
                        ),
                        y: crate::media::video_coding::mpeg4::field_motion::div2_round(
                            mvs.top.y + mvs.bottom.y,
                        ),
                    })
                }
                PVopMbContent::Inter { motion, .. } => match motion {
                    PvopMbMotion::Skipped => ObmcBlockState::NotCoded,
                    PvopMbMotion::Intra => ObmcBlockState::Intra,
                    PvopMbMotion::OneMv(mv) => ObmcBlockState::Mv(*mv),
                    PvopMbMotion::FourMv(mvs) => ObmcBlockState::Mv(mvs[b]),
                },
            };
        }
    }
    field
}
fn obmc_remote_kind(
    field: &[ObmcBlockState],
    bw: usize,
    bh: usize,
    bx: isize,
    by: isize,
) -> crate::media::video_coding::mpeg4::obmc::RemoteBlockKind {
    use crate::media::video_coding::mpeg4::obmc::{ObmcMv, RemoteBlockKind};
    if bx < 0 || by < 0 || bx as usize >= bw || by as usize >= bh {
        return RemoteBlockKind::Absent;
    }
    match field[by as usize * bw + bx as usize] {
        ObmcBlockState::Intra => RemoteBlockKind::Intra,
        ObmcBlockState::NotCoded => RemoteBlockKind::NotCoded,
        ObmcBlockState::Mv(mv) => RemoteBlockKind::Inter(ObmcMv::new(mv.x, mv.y)),
    }
}

pub fn assemble_p_vop_frame_obmc(
    store: &FrameStore,
    mb_width: usize,
    mb_height: usize,
    entries: &[PVopMbContent],
    vop_rounding_type: u8,
    bits_per_pixel: u32,
) -> Result<DecodedFrame, FrameDecodeError> {
    if bits_per_pixel > 8 {
        assemble_p_vop_frame_obmc_in::<u16>(
            store,
            mb_width,
            mb_height,
            entries,
            vop_rounding_type,
            bits_per_pixel,
        )
    } else {
        assemble_p_vop_frame_obmc_in::<u8>(
            store,
            mb_width,
            mb_height,
            entries,
            vop_rounding_type,
            bits_per_pixel,
        )
    }
}

fn assemble_p_vop_frame_obmc_in<S: Sample>(
    store: &FrameStore,
    mb_width: usize,
    mb_height: usize,
    entries: &[PVopMbContent],
    vop_rounding_type: u8,
    bits_per_pixel: u32,
) -> Result<DecodedFrame, FrameDecodeError> {
    use crate::media::video_coding::mpeg4::half_sample::{fetch_clamped_sample, split_half_pel};
    use crate::media::video_coding::mpeg4::obmc::{
        ObmcConfig, ObmcMv, ObmcNeighbourhood, obmc_predict_block,
    };
    use crate::media::video_coding::mpeg4::reconstruct::InterPredictionMacroblock;
    let expected = mb_width * mb_height;
    if entries.len() != expected {
        return Err(FrameDecodeError::MacroblockCountMismatch {
            supplied: entries.len(),
            expected,
        });
    }
    let reference = store
        .p_vop_reference()
        .ok_or(FrameDecodeError::MissingReference)?;
    let [luma_ref, cb_ref, cr_ref] = reference
        .references_as::<S>()
        .ok_or(FrameDecodeError::MissingReference)?;
    let field = obmc_block_field(entries, mb_width);
    let bw = 2 * mb_width;
    let bh = 2 * mb_height;
    let mut frame = DecodedFrame::with_bit_depth(
        mb_width * 16,
        mb_height * 16,
        VopCodingType::P,
        bits_per_pixel,
    )?;
    for (idx, entry) in entries.iter().enumerate() {
        let mb_col = idx % mb_width;
        let mb_row = idx / mb_width;
        let reconstructed = match entry {
            PVopMbContent::Intra(mb) => mb.clone(),
            PVopMbContent::FieldInter {
                mvs,
                top_field_ref,
                bottom_field_ref,
                residual,
            } => {
                let prediction = crate::media::video_coding::mpeg4::field_motion::field_motion_compensate_one_reference(
                    &luma_ref,
                    &cb_ref,
                    &cr_ref,
                    *mvs,
                    *top_field_ref,
                    *bottom_field_ref,
                    (mb_col * 16) as i32,
                    (mb_row * 16) as i32,
                    vop_rounding_type,
                );
                reconstruct_inter_macroblock(&prediction, residual, bits_per_pixel)
            }
            PVopMbContent::Inter { motion, residual } => {
                if matches!(motion, PvopMbMotion::Intra) {
                    return Err(FrameDecodeError::InterPredictionFailed { mb_col, mb_row });
                }
                let mut pred = InterPredictionMacroblock::zero();
                for b in 0..4usize {
                    let bx = 2 * mb_col + (b & 1);
                    let by = 2 * mb_row + (b >> 1);
                    let mv0 = match field[by * bw + bx] {
                        ObmcBlockState::Mv(mv) => ObmcMv::new(mv.x, mv.y),
                        _ => ObmcMv::ZERO,
                    };
                    let neighbours = ObmcNeighbourhood {
                        above: obmc_remote_kind(&field, bw, bh, bx as isize, by as isize - 1),
                        below: obmc_remote_kind(&field, bw, bh, bx as isize, by as isize + 1),
                        left: obmc_remote_kind(&field, bw, bh, bx as isize - 1, by as isize),
                        right: obmc_remote_kind(&field, bw, bh, bx as isize + 1, by as isize),
                        current_block_at_mb_bottom: (b >> 1) == 1,
                    };
                    let origin_x = (bx * 8) as i32;
                    let origin_y = (by * 8) as i32;
                    let block =
                        obmc_predict_block(mv0, neighbours, ObmcConfig::enabled(), |mv, i, j| {
                            let (ix, hx) = split_half_pel(mv.x);
                            let (iy, hy) = split_half_pel(mv.y);
                            fetch_clamped_sample(
                                &luma_ref,
                                origin_x + i as i32 + ix,
                                origin_y + j as i32 + iy,
                                hx,
                                hy,
                                vop_rounding_type,
                            )
                        });
                    let col0 = 8 * (b & 1);
                    let row0 = 8 * (b >> 1);
                    for (j, row) in block.iter().enumerate() {
                        for (i, &px) in row.iter().enumerate() {
                            pred.luma[row0 + j][col0 + i] = px.working();
                        }
                    }
                }
                let cmb_x = (mb_col * 8) as i32;
                let cmb_y = (mb_row * 8) as i32;
                let mode = BVopSampleMode::HalfPel;
                let cb = crate::media::video_coding::mpeg4::pvop_mv::predict_chroma_macroblock(
                    *motion,
                    &cb_ref,
                    cmb_x,
                    cmb_y,
                    vop_rounding_type,
                    mode,
                )
                .ok_or(FrameDecodeError::InterPredictionFailed { mb_col, mb_row })?;
                let cr = crate::media::video_coding::mpeg4::pvop_mv::predict_chroma_macroblock(
                    *motion,
                    &cr_ref,
                    cmb_x,
                    cmb_y,
                    vop_rounding_type,
                    mode,
                )
                .ok_or(FrameDecodeError::InterPredictionFailed { mb_col, mb_row })?;
                for y in 0..8 {
                    for x in 0..8 {
                        pred.cb[y][x] = cb[y * 8 + x].working();
                        pred.cr[y][x] = cr[y * 8 + x].working();
                    }
                }
                reconstruct_inter_macroblock(&pred, residual, bits_per_pixel)
            }
        };
        frame.blit_macroblock(mb_col, mb_row, &reconstructed)?;
    }
    Ok(frame)
}

pub fn assemble_b_vop_frame(
    store: &FrameStore,
    mb_width: usize,
    mb_height: usize,
    entries: &[BVopMbTexturedDecode],
    vop_rounding_type: u8,
    sample_mode: BVopSampleMode,
    bits_per_pixel: u32,
) -> Result<DecodedFrame, FrameDecodeError> {
    if bits_per_pixel > 8 {
        assemble_b_vop_frame_in::<u16>(
            store,
            mb_width,
            mb_height,
            entries,
            vop_rounding_type,
            sample_mode,
            bits_per_pixel,
        )
    } else {
        assemble_b_vop_frame_in::<u8>(
            store,
            mb_width,
            mb_height,
            entries,
            vop_rounding_type,
            sample_mode,
            bits_per_pixel,
        )
    }
}

fn assemble_b_vop_frame_in<S: Sample>(
    store: &FrameStore,
    mb_width: usize,
    mb_height: usize,
    entries: &[BVopMbTexturedDecode],
    vop_rounding_type: u8,
    sample_mode: BVopSampleMode,
    bits_per_pixel: u32,
) -> Result<DecodedFrame, FrameDecodeError> {
    let expected = mb_width * mb_height;
    if entries.len() != expected {
        return Err(FrameDecodeError::MacroblockCountMismatch {
            supplied: entries.len(),
            expected,
        });
    }
    let (forward, backward) = store
        .b_vop_references()
        .ok_or(FrameDecodeError::MissingReference)?;
    let [fwd_luma, fwd_cb, fwd_cr] = forward
        .references_as::<S>()
        .ok_or(FrameDecodeError::MissingReference)?;
    let [bwd_luma, bwd_cb, bwd_cr] = backward
        .references_as::<S>()
        .ok_or(FrameDecodeError::MissingReference)?;
    let anchors = BVopAnchorPlanes {
        forward_luma: &fwd_luma,
        backward_luma: &bwd_luma,
        forward_cb: &fwd_cb,
        backward_cb: &bwd_cb,
        forward_cr: &fwd_cr,
        backward_cr: &bwd_cr,
    };
    let mut frame = DecodedFrame::with_bit_depth(
        mb_width * 16,
        mb_height * 16,
        VopCodingType::B,
        bits_per_pixel,
    )?;
    assemble_macroblocks(&mut frame, entries.len(), mb_width, |idx| {
        let entry = &entries[idx];
        let mb_col = idx % mb_width;
        let mb_row = idx / mb_width;
        Ok(entry.motion.reconstruct(
            &anchors,
            &entry.residual,
            (mb_col * 16) as i32,
            (mb_row * 16) as i32,
            vop_rounding_type,
            entry.motion.luma_sample_mode(sample_mode),
            bits_per_pixel,
        ))
    })?;
    Ok(frame)
}

pub fn assemble_b_vop_interlaced_frame(
    store: &FrameStore,
    mb_width: usize,
    mb_height: usize,
    entries: &[crate::media::video_coding::mpeg4::bvop_mv::BVopInterlacedTexturedDecode],
    vop_rounding_type: u8,
    progressive_mode: BVopSampleMode,
    field_mode: crate::media::video_coding::mpeg4::bvop_field_motion::FieldSampleMode,
    bits_per_pixel: u32,
) -> Result<DecodedFrame, FrameDecodeError> {
    if bits_per_pixel > 8 {
        assemble_b_vop_interlaced_frame_in::<u16>(
            store,
            mb_width,
            mb_height,
            entries,
            vop_rounding_type,
            progressive_mode,
            field_mode,
            bits_per_pixel,
        )
    } else {
        assemble_b_vop_interlaced_frame_in::<u8>(
            store,
            mb_width,
            mb_height,
            entries,
            vop_rounding_type,
            progressive_mode,
            field_mode,
            bits_per_pixel,
        )
    }
}

fn assemble_b_vop_interlaced_frame_in<S: Sample>(
    store: &FrameStore,
    mb_width: usize,
    mb_height: usize,
    entries: &[crate::media::video_coding::mpeg4::bvop_mv::BVopInterlacedTexturedDecode],
    vop_rounding_type: u8,
    progressive_mode: BVopSampleMode,
    field_mode: crate::media::video_coding::mpeg4::bvop_field_motion::FieldSampleMode,
    bits_per_pixel: u32,
) -> Result<DecodedFrame, FrameDecodeError> {
    let expected = mb_width * mb_height;
    if entries.len() != expected {
        return Err(FrameDecodeError::MacroblockCountMismatch {
            supplied: entries.len(),
            expected,
        });
    }
    let (forward, backward) = store
        .b_vop_references()
        .ok_or(FrameDecodeError::MissingReference)?;
    let [fwd_luma, fwd_cb, fwd_cr] = forward
        .references_as::<S>()
        .ok_or(FrameDecodeError::MissingReference)?;
    let [bwd_luma, bwd_cb, bwd_cr] = backward
        .references_as::<S>()
        .ok_or(FrameDecodeError::MissingReference)?;
    let anchors = BVopAnchorPlanes {
        forward_luma: &fwd_luma,
        backward_luma: &bwd_luma,
        forward_cb: &fwd_cb,
        backward_cb: &bwd_cb,
        forward_cr: &fwd_cr,
        backward_cr: &bwd_cr,
    };
    let field_refs = crate::media::video_coding::mpeg4::bvop_field_motion::BVopFieldReferences {
        forward_luma: &fwd_luma,
        forward_cb: &fwd_cb,
        forward_cr: &fwd_cr,
        backward_luma: &bwd_luma,
        backward_cb: &bwd_cb,
        backward_cr: &bwd_cr,
    };
    let mut frame = DecodedFrame::with_bit_depth(
        mb_width * 16,
        mb_height * 16,
        VopCodingType::B,
        bits_per_pixel,
    )?;
    for (idx, entry) in entries.iter().enumerate() {
        let mb_col = idx % mb_width;
        let mb_row = idx / mb_width;
        let reconstructed = entry.reconstruct(
            &anchors,
            progressive_mode,
            &field_refs,
            field_mode,
            (mb_col * 16) as i32,
            (mb_row * 16) as i32,
            vop_rounding_type,
            bits_per_pixel,
        );
        frame.blit_macroblock(mb_col, mb_row, &reconstructed)?;
    }
    Ok(frame)
}
#[derive(Debug, Clone)]

pub enum SGmcMbContent {
    Gmc {
        amv: crate::media::video_coding::mpeg4::motion::MotionVector,

        residual: InterMacroblock,
    },
    Local {
        motion: PvopMbMotion,
        residual: InterMacroblock,
    },
    FieldLocal {
        mvs: crate::media::video_coding::mpeg4::field_motion::FieldMotionVectors,
        top_field_ref: bool,
        bottom_field_ref: bool,
        residual: InterMacroblock,
    },
    Intra(ReconstructedMacroblock),
}

pub fn assemble_s_gmc_vop_frame(
    store: &FrameStore,
    mb_width: usize,
    mb_height: usize,
    entries: &[SGmcMbContent],
    geometry: &WarpGeometry,
    vop_rounding_type: u8,
    sample_mode: BVopSampleMode,
    bits_per_pixel: u32,
) -> Result<DecodedFrame, FrameDecodeError> {
    if bits_per_pixel > 8 {
        assemble_s_gmc_vop_frame_in::<u16>(
            store,
            mb_width,
            mb_height,
            entries,
            geometry,
            vop_rounding_type,
            sample_mode,
            bits_per_pixel,
        )
    } else {
        assemble_s_gmc_vop_frame_in::<u8>(
            store,
            mb_width,
            mb_height,
            entries,
            geometry,
            vop_rounding_type,
            sample_mode,
            bits_per_pixel,
        )
    }
}

fn assemble_s_gmc_vop_frame_in<S: Sample>(
    store: &FrameStore,
    mb_width: usize,
    mb_height: usize,
    entries: &[SGmcMbContent],
    geometry: &WarpGeometry,
    vop_rounding_type: u8,
    sample_mode: BVopSampleMode,
    bits_per_pixel: u32,
) -> Result<DecodedFrame, FrameDecodeError> {
    let expected = mb_width * mb_height;
    if entries.len() != expected {
        return Err(FrameDecodeError::MacroblockCountMismatch {
            supplied: entries.len(),
            expected,
        });
    }
    let reference = store
        .p_vop_reference()
        .ok_or(FrameDecodeError::MissingReference)?;
    let [luma_ref, cb_ref, cr_ref] = reference
        .references_as::<S>()
        .ok_or(FrameDecodeError::MissingReference)?;
    let gmc_planes = GmcReferencePlanes {
        luma: luma_ref,
        cb: cb_ref,
        cr: cr_ref,
    };
    let mut frame = DecodedFrame::with_bit_depth(
        mb_width * 16,
        mb_height * 16,
        VopCodingType::S,
        bits_per_pixel,
    )?;
    for (idx, entry) in entries.iter().enumerate() {
        let mb_col = idx % mb_width;
        let mb_row = idx / mb_width;
        let mb_x = (mb_col * 16) as i32;
        let mb_y = (mb_row * 16) as i32;
        let reconstructed = match entry {
            SGmcMbContent::Intra(mb) => mb.clone(),
            SGmcMbContent::Gmc { residual, .. } => {
                let prediction = gmc_prediction_macroblock(
                    geometry,
                    &gmc_planes,
                    mb_x as i64,
                    mb_y as i64,
                    vop_rounding_type,
                    bits_per_pixel,
                );
                reconstruct_inter_macroblock(&prediction, residual, bits_per_pixel)
            }
            SGmcMbContent::Local { motion, residual } => {
                let prediction = predict_inter_macroblock(
                    *motion,
                    &gmc_planes.luma,
                    &gmc_planes.cb,
                    &gmc_planes.cr,
                    mb_x,
                    mb_y,
                    vop_rounding_type,
                    sample_mode,
                )
                .ok_or(FrameDecodeError::InterPredictionFailed { mb_col, mb_row })?;
                reconstruct_inter_macroblock(&prediction, residual, bits_per_pixel)
            }
            SGmcMbContent::FieldLocal {
                mvs,
                top_field_ref,
                bottom_field_ref,
                residual,
            } => {
                let prediction = match sample_mode {
                    BVopSampleMode::HalfPel => {
                        crate::media::video_coding::mpeg4::field_motion::field_motion_compensate_one_reference(
                            &gmc_planes.luma,
                            &gmc_planes.cb,
                            &gmc_planes.cr,
                            *mvs,
                            *top_field_ref,
                            *bottom_field_ref,
                            mb_x,
                            mb_y,
                            vop_rounding_type,
                        )
                    }
                    BVopSampleMode::QuarterPel { bits_per_pixel } => {
                        crate::media::video_coding::mpeg4::field_motion::field_motion_compensate_one_reference_qpel(
                            &gmc_planes.luma,
                            &gmc_planes.cb,
                            &gmc_planes.cr,
                            *mvs,
                            *top_field_ref,
                            *bottom_field_ref,
                            mb_x,
                            mb_y,
                            vop_rounding_type,
                            bits_per_pixel,
                        )
                    }
                };
                reconstruct_inter_macroblock(&prediction, residual, bits_per_pixel)
            }
        };
        frame.blit_macroblock(mb_col, mb_row, &reconstructed)?;
    }
    Ok(frame)
}
