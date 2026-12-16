// Adapted from rust_h265 0.4.1 for in-process video conversion (see SOURCE.json).
use crate::media::video_coding::hevc::cabac::{CabacContexts, CabacReader};
use crate::media::video_coding::hevc::cu_tree::{MvField, PictureState, RecycledBuffers};
use crate::media::video_coding::hevc::dpb::{
    DecodedPicture, DecodedPictureBuffer, PictureReferenceStatus, ReferencePictureSets,
    apply_ref_pic_list_modification, build_ref_pic_list_temp0, build_ref_pic_list_temp1,
    resolve_ref_pics,
};
use crate::media::video_coding::hevc::error::DecodeError;
use crate::media::video_coding::hevc::nal::{NalUnit, NalUnitType};
use crate::media::video_coding::hevc::pixel::{Pixel, PixelData};
use crate::media::video_coding::hevc::pps::{Pps, parse_pps};
use crate::media::video_coding::hevc::slice::{SliceHeader, SliceType, parse_slice_segment_header};
use crate::media::video_coding::hevc::sps::{ShortTermRps, Sps, parse_sps};
use std::sync::Arc;
type RefPicLists = (Vec<Arc<DecodedPicture>>, Vec<Arc<DecodedPicture>>);
use crate::media::video_coding::hevc::vps::parse_vps;
#[derive(Debug, Clone)]
#[non_exhaustive]
pub struct Frame {
    pub y: PixelData,
    pub u: PixelData,
    pub v: PixelData,
    pub width: u32,
    pub height: u32,
    pub pic_order_cnt: i32,
    pub bit_depth: u8,
    pub chroma_format_idc: u32,
}
enum PictureStateEnum {
    U8(PictureState<u8>),
    U16(PictureState<u16>),
}
macro_rules! with_picture_state {
    ($pic:expr, |$state:ident| $body:expr) => {
        match $pic {
            &mut PictureStateEnum::U8(ref mut $state) => $body,
            &mut PictureStateEnum::U16(ref mut $state) => $body,
        }
    };
}
struct PictureInProgress {
    side: Box<PictureDecode>,
    last_slice_header: SliceHeader,
    last_independent_slice_header: SliceHeader,
    total_ctbs: u32,
    slice_ref_pocs: Vec<(i32, crate::media::video_coding::hevc::dpb::SliceRefLists)>,
}
struct PictureDecode {
    state: PictureStateEnum,
    saved_cabac_state: Option<CabacContexts>,
    saved_wpp_cabac_state: Option<CabacContexts>,
}
impl PictureDecode {
    fn finish(
        &mut self,
        sps: &Sps,
        pps: &Pps,
        last_sh: &SliceHeader,
    ) -> Result<Frame, DecodeError> {
        with_picture_state!(&mut self.state, |state| fill_undecoded_ctbs(state));
        with_picture_state!(&mut self.state, |state| {
            crate::media::video_coding::hevc::deblock::deblock_picture(state, sps, pps, last_sh);
            crate::media::video_coding::hevc::sao::apply_sao_picture(state, sps);
            crop_frame(
                state,
                sps.pic_width_in_luma_samples,
                sps.pic_height_in_luma_samples,
                sps.cropped_width(),
                sps.cropped_height(),
                sps.conf_win_left_offset,
                sps.conf_win_top_offset,
                last_sh.poc,
                sps.bit_depth_luma,
            )
        })
    }
}
struct SliceJob {
    rbsp: Vec<u8>,
    epb_positions: Vec<u32>,
    sh: SliceHeader,
    sps: Arc<Sps>,
    pps: Arc<Pps>,
    tile_tables: Arc<TileScanTables>,
    slice_params: crate::media::video_coding::hevc::cu_tree::SliceParams,
    recorded_slice_addr: i32,
    slice_start_ts: u32,
    slice_starts_tile: bool,
    tile_col_start: Vec<u32>,
    segment_starts_qp_chain: bool,
    cabac_byte_offset: usize,
    nal_slice_data_start: u32,
}
impl PictureDecode {
    fn decode_slice(&mut self, job: &SliceJob) -> Result<(), DecodeError> {
        let (sps, pps, sh) = (&*job.sps, &*job.pps, &job.sh);
        let tile_tables = &*job.tile_tables;
        let pic_width_in_ctbs_for_init = sps.pic_width_in_ctbs_y();
        let wpp_for_init = pps.entropy_coding_sync_enabled_flag;
        let slice_starts_tile = job.slice_starts_tile;
        let tile_col_start = &job.tile_col_start;
        let slice_start_ts = job.slice_start_ts;
        let cabac_byte_offset = job.cabac_byte_offset;
        let nal_slice_data_start = job.nal_slice_data_start;
        let epb_positions: &[u32] = &job.epb_positions;
        let recorded_slice_addr = job.recorded_slice_addr;
        let pic_width_in_ctbs = sps.pic_width_in_ctbs_y();
        let total_ctbs = pic_width_in_ctbs * sps.pic_height_in_ctbs_y();
        let mut contexts = if sh.dependent_slice_segment_flag && slice_starts_tile {
            CabacContexts::init(sh.slice_qp_y, sh.slice_type, sh.cabac_init_flag)
        } else if sh.dependent_slice_segment_flag {
            let w = pic_width_in_ctbs_for_init;
            let addr = sh.slice_segment_address;
            let col = addr % w;
            let on_row_start = col == tile_col_start[col as usize];
            if wpp_for_init && on_row_start {
                let parent_addr = job.recorded_slice_addr;
                let tr_available = addr >= w && col + 1 < w && {
                    let tr = (addr - w + 1) as usize;
                    let tr_slice = match &self.state {
                        PictureStateEnum::U8(st) => st.tab_slice_addr_rs[tr],
                        PictureStateEnum::U16(st) => st.tab_slice_addr_rs[tr],
                    };
                    tile_tables.tile_id[tr] == tile_tables.tile_id[addr as usize]
                        && tr_slice == parent_addr
                };
                if tr_available {
                    self.saved_wpp_cabac_state
                        .ok_or(DecodeError::InvalidSyntax(
                            "dependent WPP slice at row start without a saved WPP context state",
                        ))?
                } else {
                    CabacContexts::init(sh.slice_qp_y, sh.slice_type, sh.cabac_init_flag)
                }
            } else {
                self.saved_cabac_state.ok_or(DecodeError::InvalidSyntax(
                    "dependent slice segment without a saved CABAC state",
                ))?
            }
        } else {
            CabacContexts::init(sh.slice_qp_y, sh.slice_type, sh.cabac_init_flag)
        };
        with_picture_state!(&mut self.state, |state| {
            state.first_qp_group = job.segment_starts_qp_chain;
            if !sh.dependent_slice_segment_flag {
                state.last_qp_y = sh.slice_qp_y;
            }
            state.cu_qp_offset_cb = 0;
            state.cu_qp_offset_cr = 0;
        });
        let wpp = pps.entropy_coding_sync_enabled_flag;
        let mut saved_state: Option<CabacContexts> = if sh.dependent_slice_segment_flag {
            self.saved_wpp_cabac_state
        } else {
            None
        };
        let mut cabac = CabacReader::new(&job.rbsp, cabac_byte_offset)?;
        let slice_ctx = crate::media::video_coding::hevc::wavefront::SliceContext {
            sps,
            pps,
            sh,
            slice_params: &job.slice_params,
            recorded_slice_addr,
        };
        type CtbLoopResult = Result<(u32, Option<CabacContexts>, CabacContexts), DecodeError>;
        let ctb_loop_result: CtbLoopResult = with_picture_state!(&mut self.state, |state| {
            let mut more_data = true;
            let mut ctb_addr_ts: u32 = slice_start_ts;
            let mut substream_idx: u32 = 0;
            while more_data && ctb_addr_ts < total_ctbs {
                let ctb_addr_rs = tile_tables.ctb_addr_ts_to_rs[ctb_addr_ts as usize];
                let col = ctb_addr_rs % pic_width_in_ctbs;
                let is_first_ctb_of_slice = ctb_addr_ts == slice_start_ts;
                let is_tile_start = if is_first_ctb_of_slice {
                    false
                } else {
                    let prev_ts = ctb_addr_ts - 1;
                    let prev_rs = tile_tables.ctb_addr_ts_to_rs[prev_ts as usize];
                    tile_tables.tile_id[ctb_addr_rs as usize]
                        != tile_tables.tile_id[prev_rs as usize]
                };
                let is_row_start = col == tile_col_start[col as usize];
                let needs_wpp_reinit = wpp && is_row_start && !is_first_ctb_of_slice;
                if is_tile_start || needs_wpp_reinit {
                    substream_idx += 1;
                    let ep_idx = substream_idx as usize;
                    if ep_idx == 0 || ep_idx > sh.entry_point_offsets.len() {
                        return Err(DecodeError::InvalidSyntax(
                            "slice missing entry_point_offset for substream",
                        ));
                    }
                    let nal_offset_from_start = sh.entry_point_offsets[ep_idx - 1];
                    let nal_target = nal_slice_data_start.saturating_add(nal_offset_from_start);
                    let epbs_in_data_prefix = epb_positions
                        .iter()
                        .filter(|&&p| p >= nal_slice_data_start && p < nal_target)
                        .count() as u32;
                    let rbsp_offset_from_start = nal_offset_from_start - epbs_in_data_prefix;
                    let byte_offset = cabac_byte_offset + rbsp_offset_from_start as usize;
                    cabac.reinit_at(byte_offset)?;
                    let tr_available =
                        wpp && ctb_addr_rs >= pic_width_in_ctbs && col + 1 < pic_width_in_ctbs && {
                            let tr = (ctb_addr_rs - pic_width_in_ctbs + 1) as usize;
                            tile_tables.tile_id[tr] == tile_tables.tile_id[ctb_addr_rs as usize]
                                && state.tab_slice_addr_rs[tr] == recorded_slice_addr
                        };
                    if tr_available {
                        contexts = *saved_state.as_ref().ok_or(DecodeError::InvalidSyntax(
                            "WPP row start without a saved context state",
                        ))?;
                    } else {
                        contexts =
                            CabacContexts::init(sh.slice_qp_y, sh.slice_type, sh.cabac_init_flag);
                    }
                    state.first_qp_group = true;
                }
                if state.decoded_rows.frozen(ctb_addr_rs as usize) {
                    return Err(DecodeError::InvalidSyntax(
                        "slice segment overlaps CTB rows already decoded",
                    ));
                }
                let result = crate::media::video_coding::hevc::wavefront::decode_ctb(
                    &mut cabac,
                    &mut contexts,
                    state,
                    &slice_ctx,
                    ctb_addr_rs,
                    ctb_addr_ts,
                );
                if result.is_ok() {
                    state.decoded_rows.mark(ctb_addr_rs as usize);
                }
                more_data = result?;
                ctb_addr_ts += 1;
                if wpp && col == tile_col_start[col as usize] + 1 {
                    saved_state = Some(contexts);
                }
            }
            if more_data {
                return Err(DecodeError::InvalidSyntax(
                    "slice did not end on terminate bin",
                ));
            }
            Ok((ctb_addr_ts, saved_state, contexts))
        });
        let (_, final_saved_state, final_contexts_state) = ctb_loop_result?;
        self.saved_cabac_state = Some(final_contexts_state);
        self.saved_wpp_cabac_state = final_saved_state;
        Ok(())
    }
}
#[derive(Debug, Clone)]
struct TileScanTables {
    ctb_addr_rs_to_ts: Vec<u32>,
    ctb_addr_ts_to_rs: Vec<u32>,
    tile_id: Vec<u32>,
}
impl TileScanTables {
    fn build(sps: &Sps, pps: &Pps) -> Self {
        let pic_w_ctbs = sps.pic_width_in_ctbs_y() as usize;
        let pic_h_ctbs = sps.pic_height_in_ctbs_y() as usize;
        let total = pic_w_ctbs * pic_h_ctbs;
        let mut rs_to_ts = vec![0u32; total];
        let mut ts_to_rs = vec![0u32; total];
        let mut tile_id = vec![0u32; total];
        let n_cols = pps.num_tile_columns;
        let n_rows = pps.num_tile_rows;
        let mut col_bd = vec![0u32; n_cols + 1];
        for i in 0..n_cols {
            col_bd[i + 1] = col_bd[i] + pps.column_widths_in_ctbs[i];
        }
        let mut row_bd = vec![0u32; n_rows + 1];
        for i in 0..n_rows {
            row_bd[i + 1] = row_bd[i] + pps.row_heights_in_ctbs[i];
        }
        for ctb_addr_rs in 0..total {
            let tb_x = (ctb_addr_rs % pic_w_ctbs) as u32;
            let tb_y = (ctb_addr_rs / pic_w_ctbs) as u32;
            let mut tile_x = 0usize;
            for i in 0..n_cols {
                if tb_x < col_bd[i + 1] {
                    tile_x = i;
                    break;
                }
            }
            let mut tile_y = 0usize;
            for i in 0..n_rows {
                if tb_y < row_bd[i + 1] {
                    tile_y = i;
                    break;
                }
            }
            let mut val: u32 = 0;
            for i in 0..tile_x {
                val += pps.row_heights_in_ctbs[tile_y] * pps.column_widths_in_ctbs[i];
            }
            for i in 0..tile_y {
                val += (pic_w_ctbs as u32) * pps.row_heights_in_ctbs[i];
            }
            val += (tb_y - row_bd[tile_y]) * pps.column_widths_in_ctbs[tile_x]
                + (tb_x - col_bd[tile_x]);
            rs_to_ts[ctb_addr_rs] = val;
            if (val as usize) < total {
                ts_to_rs[val as usize] = ctb_addr_rs as u32;
            }
        }
        let mut cur_id: u32 = 0;
        for j in 0..n_rows {
            for i in 0..n_cols {
                for y in row_bd[j]..row_bd[j + 1] {
                    for x in col_bd[i]..col_bd[i + 1] {
                        let rs = (y as usize) * pic_w_ctbs + x as usize;
                        if rs < total {
                            tile_id[rs] = cur_id;
                        }
                    }
                }
                cur_id += 1;
            }
        }
        Self {
            ctb_addr_rs_to_ts: rs_to_ts,
            ctb_addr_ts_to_rs: ts_to_rs,
            tile_id,
        }
    }
}
#[derive(Clone, Copy, Debug)]
pub struct DecodeLimits {
    pub max_picture_pixels: u64,
    pub max_picture_memory_bytes: u64,
}
impl Default for DecodeLimits {
    fn default() -> Self {
        Self {
            max_picture_pixels: 35_651_584,
            max_picture_memory_bytes: 512 * 1024 * 1024,
        }
    }
}
#[derive(Default)]
pub struct Decoder {
    limits: DecodeLimits,

    sps: Option<Arc<Sps>>,
    pps: Option<Arc<Pps>>,
    tile_tables: Option<Arc<TileScanTables>>,
    current_picture: Option<PictureInProgress>,
    dpb: DecodedPictureBuffer,
    prev_tid0_poc: i32,
    seen_picture: bool,
    after_eos: bool,
    skip_rasl: bool,
    current_rps: ReferencePictureSets,
    current_ref_list_l0: Vec<Arc<DecodedPicture>>,
    current_ref_list_l1: Vec<Arc<DecodedPicture>>,
    sps_table: Vec<Option<Result<Sps, DecodeError>>>,
    pps_table: Vec<Option<Result<Pps, DecodeError>>>,
    active_sps_id: Option<u32>,
    active_pps_id: Option<u32>,
    parameter_sets_changed: bool,

    output_queue: crate::media::video_coding::hevc::output::OutputQueue,

    pool: PicturePool,
}
fn fill_undecoded_ctbs<P: Pixel>(
    state: &mut crate::media::video_coding::hevc::cu_tree::PictureState<P>,
) {
    let ctb = 1usize << state.log2_ctb_size;
    let (w, h) = (state.width as usize, state.height as usize);
    let ctb_w = w.div_ceil(ctb);
    let mid = |bd: u8| P::from_i32_clamped(1 << (bd - 1), bd);
    let (mid_y, mid_c) = (mid(state.bit_depth), mid(state.bit_depth_c));
    let (sw, sh) = (state.chroma_shift_w, state.chroma_shift_h);
    for rs in 0..state.tab_slice_addr_rs.len() {
        if state.tab_slice_addr_rs[rs] != -1 {
            continue;
        }
        let (x0, y0) = ((rs % ctb_w) * ctb, (rs / ctb_w) * ctb);
        let (x1, y1) = ((x0 + ctb).min(w), (y0 + ctb).min(h));
        let ys = state.y_stride;
        for y in y0..y1 {
            state.y_plane[y * ys + x0..y * ys + x1].fill(mid_y);
        }
        if state.chroma_array_type != 0 {
            let cs = state.uv_stride;
            let (cx0, cx1) = (x0 >> sw, x1.div_ceil(1 << sw));
            for y in (y0 >> sh)..y1.div_ceil(1 << sh) {
                state.u_plane[y * cs + cx0..y * cs + cx1].fill(mid_c);
                state.v_plane[y * cs + cx0..y * cs + cx1].fill(mid_c);
            }
        }
    }
}
#[derive(Default)]
struct PicturePool {
    state_u8: Option<PictureState<u8>>,
    state_u16: Option<PictureState<u16>>,
    planes_u8: Vec<([Vec<u8>; 3], Vec<MvField>)>,
    planes_u16: Vec<([Vec<u16>; 3], Vec<MvField>)>,
}
const POOLED_PLANE_SETS: usize = 2;
impl PicturePool {
    fn new_state(&mut self, sps: &Sps) -> PictureStateEnum {
        if sps.needs_u16_samples() {
            let (planes, mvf) = self
                .planes_u16
                .pop()
                .map_or((None, None), |(p, m)| (Some(p), Some(m)));
            let recycled = RecycledBuffers {
                state: self.state_u16.take(),
                planes,
                mvf,
            };
            PictureStateEnum::U16(PictureState::new_recycled(sps, recycled))
        } else {
            let (planes, mvf) = self
                .planes_u8
                .pop()
                .map_or((None, None), |(p, m)| (Some(p), Some(m)));
            let recycled = RecycledBuffers {
                state: self.state_u8.take(),
                planes,
                mvf,
            };
            PictureStateEnum::U8(PictureState::new_recycled(sps, recycled))
        }
    }
    fn recycle_state(&mut self, state: PictureStateEnum) {
        match state {
            PictureStateEnum::U8(s) => self.state_u8 = Some(s),
            PictureStateEnum::U16(s) => self.state_u16 = Some(s),
        }
    }
    fn recycle_picture(&mut self, pic: Arc<DecodedPicture>) {
        let Ok(pic) = Arc::try_unwrap(pic) else {
            return;
        };
        let mvf = pic.tab_mvf;
        match pic.planes {
            crate::media::video_coding::hevc::dpb::PicturePlanes::U8(p)
                if self.planes_u8.len() < POOLED_PLANE_SETS =>
            {
                self.planes_u8.push((p, mvf));
            }
            crate::media::video_coding::hevc::dpb::PicturePlanes::U16(p)
                if self.planes_u16.len() < POOLED_PLANE_SETS =>
            {
                self.planes_u16.push((p, mvf));
            }
            _ => {}
        }
    }
}
fn new_picture_state(sps: &Sps) -> PictureStateEnum {
    if sps.needs_u16_samples() {
        PictureStateEnum::U16(PictureState::<u16>::new(sps))
    } else {
        PictureStateEnum::U8(PictureState::<u8>::new(sps))
    }
}
fn generated_reference<P: Pixel>(
    state: &mut crate::media::video_coding::hevc::cu_tree::PictureState<P>,
    poc: i32,
) -> Arc<DecodedPicture> {
    fill_undecoded_ctbs(state);
    let (width, height) = (state.width, state.height);
    let (y_stride, uv_stride) = (state.y_stride, state.uv_stride);
    let (chroma_shift_w, chroma_shift_h) = (state.chroma_shift_w, state.chroma_shift_h);
    let (y, u, v, tab_mvf, log2_min_pu_size, min_pu_width, log2_ctb_size) =
        state.take_planes_and_mvf();
    let mut dp = DecodedPicture::new_with_mvf(
        y,
        u,
        v,
        width,
        height,
        poc,
        tab_mvf,
        log2_min_pu_size,
        min_pu_width,
        log2_ctb_size,
    );
    dp.y_stride = y_stride;
    dp.uv_stride = uv_stride;
    dp.chroma_shift_w = chroma_shift_w;
    dp.chroma_shift_h = chroma_shift_h;
    Arc::new(dp)
}
fn crop_frame<P: Pixel>(
    state: &crate::media::video_coding::hevc::cu_tree::PictureState<P>,
    coded_w: u32,
    coded_h: u32,
    cropped_w: u32,
    cropped_h: u32,
    left_offset: u32, // in chroma sample units
    top_offset: u32,  // in chroma sample units
    poc: i32,
    bit_depth: u8,
) -> Result<Frame, DecodeError> {
    let luma_left = left_offset
        .checked_shl(state.chroma_shift_w)
        .filter(|v| v >> state.chroma_shift_w == left_offset)
        .and_then(|value| usize::try_from(value).ok())
        .ok_or(DecodeError::InvalidSyntax("invalid luma crop offset"))?;
    let luma_top = top_offset
        .checked_shl(state.chroma_shift_h)
        .filter(|v| v >> state.chroma_shift_h == top_offset)
        .and_then(|value| usize::try_from(value).ok())
        .ok_or(DecodeError::InvalidSyntax("invalid luma crop offset"))?;
    let cw = usize::try_from(cropped_w)
        .map_err(|_| DecodeError::InvalidSyntax("invalid cropped width"))?;
    let ch = usize::try_from(cropped_h)
        .map_err(|_| DecodeError::InvalidSyntax("invalid cropped height"))?;
    let coded_w =
        usize::try_from(coded_w).map_err(|_| DecodeError::InvalidSyntax("invalid coded width"))?;
    let coded_h =
        usize::try_from(coded_h).map_err(|_| DecodeError::InvalidSyntax("invalid coded height"))?;
    if luma_left.checked_add(cw).is_none_or(|end| end > coded_w)
        || luma_top.checked_add(ch).is_none_or(|end| end > coded_h)
    {
        return Err(DecodeError::InvalidSyntax(
            "conformance window exceeds picture dimensions",
        ));
    }
    let stride_y = state.y_stride;
    let stride_uv = state.uv_stride;
    let chroma_format_idc = state.chroma_array_type;
    let no_crop =
        luma_left == 0 && luma_top == 0 && cw == stride_y && ch == state.y_plane.len() / stride_y;
    if no_crop {
        return Ok(Frame {
            y: P::wrap_vec(state.y_plane[0..state.y_plane.len()].to_vec()),
            u: P::wrap_vec(state.u_plane[0..state.u_plane.len()].to_vec()),
            v: P::wrap_vec(state.v_plane[0..state.v_plane.len()].to_vec()),
            width: cropped_w,
            height: cropped_h,
            pic_order_cnt: poc,
            bit_depth,
            chroma_format_idc,
        });
    }
    let mut y = Vec::with_capacity(cw * ch);
    for row in 0..ch {
        let src_row = luma_top + row;
        let start = src_row
            .checked_mul(stride_y)
            .and_then(|value| value.checked_add(luma_left))
            .ok_or(DecodeError::InvalidSyntax("invalid luma crop range"))?;
        let end = start
            .checked_add(cw)
            .ok_or(DecodeError::InvalidSyntax("invalid luma crop range"))?;
        y.extend_from_slice(
            state
                .y_plane
                .get(start..end)
                .ok_or(DecodeError::InvalidSyntax("invalid luma crop range"))?,
        );
    }
    let cw_c = cw >> state.chroma_shift_w;
    let ch_c = ch >> state.chroma_shift_h;
    let chroma_left = usize::try_from(left_offset)
        .map_err(|_| DecodeError::InvalidSyntax("invalid chroma crop offset"))?;
    let chroma_top = usize::try_from(top_offset)
        .map_err(|_| DecodeError::InvalidSyntax("invalid chroma crop offset"))?;
    let mut u = Vec::with_capacity(cw_c * ch_c);
    let mut v = Vec::with_capacity(cw_c * ch_c);
    for row in 0..ch_c {
        let src_row = chroma_top + row;
        let start = src_row
            .checked_mul(stride_uv)
            .and_then(|value| value.checked_add(chroma_left))
            .ok_or(DecodeError::InvalidSyntax("invalid chroma crop range"))?;
        let end = start
            .checked_add(cw_c)
            .ok_or(DecodeError::InvalidSyntax("invalid chroma crop range"))?;
        u.extend_from_slice(
            state
                .u_plane
                .get(start..end)
                .ok_or(DecodeError::InvalidSyntax("invalid chroma crop range"))?,
        );
        v.extend_from_slice(
            state
                .v_plane
                .get(start..end)
                .ok_or(DecodeError::InvalidSyntax("invalid chroma crop range"))?,
        );
    }
    Ok(Frame {
        y: P::wrap_vec(y),
        u: P::wrap_vec(u),
        v: P::wrap_vec(v),
        width: cropped_w,
        height: cropped_h,
        pic_order_cnt: poc,
        bit_depth,
        chroma_format_idc,
    })
}
impl Decoder {
    pub fn with_limits(limits: DecodeLimits) -> Self {
        let mut decoder = Self::default();
        decoder.limits = limits;
        decoder
    }
    pub fn next_output(&mut self) -> Option<Frame> {
        self.output_queue.pop()
    }
    fn validate_picture_limits(&self, sps: &Sps) -> Result<(), DecodeError> {
        let pixels = u64::from(sps.pic_width_in_luma_samples)
            .checked_mul(u64::from(sps.pic_height_in_luma_samples))
            .ok_or(DecodeError::ResourceLimit("picture pixel count overflow"))?;
        if pixels > self.limits.max_picture_pixels {
            return Err(DecodeError::ResourceLimit("picture pixel count"));
        }
        let ctb_size = 1u64 << sps.ctb_log2_size_y;
        let width = u64::from(sps.pic_width_in_luma_samples).div_ceil(ctb_size) * ctb_size;
        let height = u64::from(sps.pic_height_in_luma_samples).div_ceil(ctb_size) * ctb_size;
        let aligned_pixels = width.checked_mul(height).ok_or(DecodeError::ResourceLimit(
            "picture memory estimate overflow",
        ))?;
        let pixel_bytes = if sps.needs_u16_samples() { 2 } else { 1 };
        let plane_bytes =
            aligned_pixels
                .checked_mul(3 * pixel_bytes)
                .ok_or(DecodeError::ResourceLimit(
                    "picture memory estimate overflow",
                ))?;
        let min_pu_count = aligned_pixels >> 4;
        let min_cb_count = aligned_pixels >> (2 * sps.min_cb_log2_size_y);
        let min_tb_count = aligned_pixels >> (2 * sps.min_tb_log2_size_y);
        let ctb_count = (width / ctb_size) * (height / ctb_size);
        let table_bytes = min_pu_count
            .checked_mul((std::mem::size_of::<MvField>() + 1) as u64)
            .and_then(|n| n.checked_add(min_cb_count * 3))
            .and_then(|n| n.checked_add(aligned_pixels / 8))
            .and_then(|n| n.checked_add(min_tb_count * 5))
            .and_then(|n| {
                n.checked_add(
                    ctb_count
                        * (std::mem::size_of::<crate::media::video_coding::hevc::sao::SaoParams>()
                            as u64
                            + 18),
                )
            })
            .ok_or(DecodeError::ResourceLimit(
                "picture memory estimate overflow",
            ))?;
        let estimated_bytes =
            plane_bytes
                .checked_add(table_bytes)
                .ok_or(DecodeError::ResourceLimit(
                    "picture memory estimate overflow",
                ))?;
        if estimated_bytes > self.limits.max_picture_memory_bytes {
            return Err(DecodeError::ResourceLimit("estimated picture memory"));
        }
        Ok(())
    }
    pub fn decode_nal(&mut self, nal: &NalUnit<'_>) -> Result<(), DecodeError> {
        if nal.nuh_layer_id > 0 {
            return Ok(());
        }
        match nal.nal_unit_type {
            NalUnitType::Vps => {
                parse_vps(&nal.rbsp)?;
                Ok(())
            }
            NalUnitType::Sps => {
                let parsed = parse_sps(&nal.rbsp).and_then(|sps| {
                    self.validate_picture_limits(&sps)?;
                    Ok(sps)
                });
                let id = match &parsed {
                    Ok(sps) => Some(sps.sps_seq_parameter_set_id),
                    Err(_) => crate::media::video_coding::hevc::sps::peek_sps_id(&nal.rbsp),
                };
                let err = parsed.as_ref().err().cloned();
                let id = match id {
                    Some(id) if id <= 15 => id as usize,
                    _ => {
                        return Err(err.unwrap_or(DecodeError::InvalidSyntax(
                            "sps_seq_parameter_set_id > 15",
                        )));
                    }
                };
                if self.sps_table.len() <= id {
                    self.sps_table.resize(id + 1, None);
                }
                self.sps_table[id] = Some(parsed);
                self.parameter_sets_changed = true;
                err.map_or(Ok(()), Err)
            }
            NalUnitType::Pps => {
                let parsed = parse_pps(&nal.rbsp);
                let id = match &parsed {
                    Ok(pps) => Some(pps.pps_pic_parameter_set_id),
                    Err(_) => crate::media::video_coding::hevc::pps::peek_pps_id(&nal.rbsp),
                };
                let err = parsed.as_ref().err().cloned();
                let id = match id {
                    Some(id) if id <= 63 => id as usize,
                    _ => {
                        return Err(err.unwrap_or(DecodeError::InvalidSyntax(
                            "pps_pic_parameter_set_id > 63",
                        )));
                    }
                };
                if self.pps_table.len() <= id {
                    self.pps_table.resize(id + 1, None);
                }
                self.pps_table[id] = Some(parsed);
                self.parameter_sets_changed = true;
                err.map_or(Ok(()), Err)
            }
            NalUnitType::Eos => {
                let frame = self.end_picture()?;
                self.after_eos = true;
                Ok(frame)
            }
            NalUnitType::Aud | NalUnitType::Eob => self.end_picture(),
            t if t.is_vcl() => self.decode_slice(nal, t),
            _ => Ok(()),
        }
    }
    pub fn flush(&mut self) -> Result<(), DecodeError> {
        self.end_picture()?;
        self.output_queue.output_all();
        Ok(())
    }
    fn end_picture(&mut self) -> Result<(), DecodeError> {
        match self.current_picture.take() {
            Some(pic) => self.finish_picture(pic),
            None => Ok(()),
        }
    }
    fn decode_slice(&mut self, nal: &NalUnit<'_>, nut: NalUnitType) -> Result<(), DecodeError> {
        if nal.rbsp.first().is_some_and(|b| b & 0x80 != 0) {
            self.end_picture()?;
            self.activate_parameter_sets(nal, nut)?;
        }
        {
            let sps = self
                .sps
                .as_ref()
                .ok_or(DecodeError::InvalidSyntax("slice without active SPS"))?;
            let pps = self
                .pps
                .as_mut()
                .ok_or(DecodeError::InvalidSyntax("slice without active PPS"))?;
            if pps.column_widths_in_ctbs.is_empty() {
                Arc::make_mut(pps).resolve_tile_geometry(sps)?;
            }
            if self.tile_tables.is_none() {
                self.tile_tables = Some(Arc::new(TileScanTables::build(sps, pps)));
            }
        }
        let sps = self.sps.as_ref().expect("sps present above");
        let pps = self.pps.as_ref().expect("pps present above");
        let tile_tables = self.tile_tables.as_ref().expect("tile tables built above");
        let mut sh = parse_slice_segment_header(&nal.rbsp, nut, sps, pps)?;
        sh.temporal_id = nal.temporal_id;
        if sh.dependent_slice_segment_flag {
            let pic = self
                .current_picture
                .as_ref()
                .ok_or(DecodeError::InvalidSyntax(
                    "dependent slice segment without an active picture",
                ))?;
            let parent = &pic.last_independent_slice_header;
            sh.slice_type = parent.slice_type;
            sh.pic_output_flag = parent.pic_output_flag;
            sh.slice_pic_order_cnt_lsb = parent.slice_pic_order_cnt_lsb;
            sh.slice_sao_luma_flag = parent.slice_sao_luma_flag;
            sh.slice_sao_chroma_flag = parent.slice_sao_chroma_flag;
            sh.slice_qp_delta = parent.slice_qp_delta;
            sh.slice_qp_y = parent.slice_qp_y;
            sh.slice_cb_qp_offset = parent.slice_cb_qp_offset;
            sh.slice_cr_qp_offset = parent.slice_cr_qp_offset;
            sh.cu_chroma_qp_offset_enabled_flag = parent.cu_chroma_qp_offset_enabled_flag;
            sh.slice_deblocking_filter_disabled_flag = parent.slice_deblocking_filter_disabled_flag;
            sh.slice_beta_offset_div2 = parent.slice_beta_offset_div2;
            sh.slice_tc_offset_div2 = parent.slice_tc_offset_div2;
            sh.short_term_ref_pic_set_sps_flag = parent.short_term_ref_pic_set_sps_flag;
            sh.short_term_ref_pic_set_idx = parent.short_term_ref_pic_set_idx;
            sh.short_term_rps = parent.short_term_rps.clone();
            sh.long_term_rps = parent.long_term_rps.clone();
            sh.slice_temporal_mvp_enabled_flag = parent.slice_temporal_mvp_enabled_flag;
            sh.num_ref_idx_l0_active_minus1 = parent.num_ref_idx_l0_active_minus1;
            sh.num_ref_idx_l1_active_minus1 = parent.num_ref_idx_l1_active_minus1;
            sh.mvd_l1_zero_flag = parent.mvd_l1_zero_flag;
            sh.cabac_init_flag = parent.cabac_init_flag;
            sh.collocated_from_l0_flag = parent.collocated_from_l0_flag;
            sh.collocated_ref_idx = parent.collocated_ref_idx;
            sh.max_num_merge_cand = parent.max_num_merge_cand;
            sh.ref_pic_list_modification = parent.ref_pic_list_modification.clone();
            sh.pred_weight_table = parent.pred_weight_table.clone();
            sh.slice_loop_filter_across_slices_enabled_flag =
                parent.slice_loop_filter_across_slices_enabled_flag;
            sh.poc = parent.poc;
        }
        let mut starts_new_sequence = false;
        let mut irap_no_rasl_output = false;
        if sh.first_slice_segment_in_pic_flag {
            let no_rasl_output_flag =
                nut.is_irap() && (!nut.is_cra() || !self.seen_picture || self.after_eos);
            starts_new_sequence = no_rasl_output_flag && self.seen_picture;
            irap_no_rasl_output = no_rasl_output_flag;
            if nut.is_irap() {
                self.skip_rasl = no_rasl_output_flag;
            }
            self.seen_picture = true;
            self.after_eos = false;
            if matches!(nut, NalUnitType::RaslN | NalUnitType::RaslR) && self.skip_rasl {
                return Ok(());
            }
            if nut.is_idr() {
                sh.poc = 0;
            } else {
                sh.poc = Self::compute_poc(
                    self.prev_tid0_poc,
                    sh.slice_pic_order_cnt_lsb,
                    sps.log2_max_pic_order_cnt_lsb,
                    no_rasl_output_flag,
                )
                .ok_or(DecodeError::InvalidSyntax("PicOrderCntVal out of range"))?;
            }
        } else if matches!(nut, NalUnitType::RaslN | NalUnitType::RaslR) && self.skip_rasl {
            return Ok(());
        } else if !sh.dependent_slice_segment_flag {
            if let Some(pic) = self.current_picture.as_ref() {
                sh.poc = pic.last_independent_slice_header.poc;
            }
        }
        let pic_width_in_ctbs_for_init = sps.pic_width_in_ctbs_y();
        let wpp_for_init = pps.entropy_coding_sync_enabled_flag;
        let tiles_for_init = pps.tiles_enabled_flag;
        let slice_start_ts = *tile_tables
            .ctb_addr_rs_to_ts
            .get(sh.slice_segment_address as usize)
            .ok_or(DecodeError::InvalidSyntax(
                "slice_segment_address out of range",
            ))?;
        let tile_of_ts = |ts: u32| {
            tile_tables
                .ctb_addr_ts_to_rs
                .get(ts as usize)
                .and_then(|&rs| tile_tables.tile_id.get(rs as usize))
                .copied()
        };
        let slice_starts_tile = tiles_for_init
            && (slice_start_ts == 0
                || tile_of_ts(slice_start_ts) != tile_of_ts(slice_start_ts - 1));
        let tile_col_start: Vec<u32> = {
            let w = pic_width_in_ctbs_for_init as usize;
            let mut starts = vec![0u32; w];
            for c in 1..w {
                starts[c] = if tile_tables.tile_id[c] != tile_tables.tile_id[c - 1] {
                    c as u32
                } else {
                    starts[c - 1]
                };
            }
            starts
        };
        let cabac_byte_offset = sh.header_size_bits / 8;
        CabacReader::new(&nal.rbsp, cabac_byte_offset)?;
        let nal_slice_data_start = {
            let mut nss = cabac_byte_offset as u32;
            for &p in &nal.epb_positions {
                if p < nss {
                    nss += 1;
                } else {
                    break;
                }
            }
            nss
        };
        let pic_width_in_ctbs = sps.pic_width_in_ctbs_y();
        let pic_height_in_ctbs = sps.pic_height_in_ctbs_y();
        let total_ctbs = pic_width_in_ctbs * pic_height_in_ctbs;
        if sh.first_slice_segment_in_pic_flag {
            {
                let sps_for_rps = self.sps.as_ref().expect("sps present");
                let sps_st_rps = sps_for_rps.st_ref_pic_sets.clone();
                let log2_max_poc_lsb = sps_for_rps.log2_max_pic_order_cnt_lsb;
                let mut rps =
                    Self::derive_rps_from_slice_header_parts(&sh, &sps_st_rps, log2_max_poc_lsb)?;
                if nut.is_irap() {
                    rps.st_curr_before.clear();
                    rps.st_curr_after.clear();
                    rps.lt_curr.clear();
                }
                if irap_no_rasl_output {
                    self.dpb.unmark_all_references();
                } else {
                    Self::apply_rps_marking(&mut rps, &self.dpb, log2_max_poc_lsb);
                }
                self.current_rps = rps;
                {
                    if starts_new_sequence {
                        let no_output = nut.is_cra() || sh.no_output_of_prior_pics_flag;
                        self.output_queue.start_new_sequence(no_output);
                    } else {
                        let limits =
                            crate::media::video_coding::hevc::output::OutputLimits::from_sps(
                                sps_for_rps,
                            );
                        let refs: Vec<i32> = self
                            .dpb
                            .pictures()
                            .iter()
                            .filter(|p| p.is_reference())
                            .map(|p| p.poc)
                            .collect();
                        self.output_queue
                            .before_picture(&limits, refs.len(), |poc| refs.contains(&poc));
                    }
                }
            }
            Self::generate_missing_refs(&self.current_rps, &mut self.dpb, sps);
            let mut ps_enum = self.pool.new_state(sps);
            with_picture_state!(&mut ps_enum, |ps| {
                let n = ps.tab_tile_id.len();
                ps.tab_tile_id.copy_from_slice(&tile_tables.tile_id[..n]);
                ps.filter_across_tiles = pps.loop_filter_across_tiles_enabled_flag;
                ps.qpy_pred = sh.slice_qp_y;
                ps.last_qp_y = sh.slice_qp_y;
                ps.first_qp_group = !sh.dependent_slice_segment_flag;
            });
            let side = Box::new(PictureDecode {
                state: ps_enum,
                saved_cabac_state: None,
                saved_wpp_cabac_state: None,
            });
            self.current_picture = Some(PictureInProgress {
                side,
                last_slice_header: sh.clone(),
                last_independent_slice_header: sh.clone(),
                total_ctbs,
                slice_ref_pocs: Vec::new(),
            });
        } else {
            let pic = self
                .current_picture
                .as_ref()
                .ok_or(DecodeError::InvalidSyntax(
                    "non-first slice segment without an active picture",
                ))?;
            if pic.total_ctbs != total_ctbs {
                return Err(DecodeError::InvalidSyntax(
                    "slice SPS dimensions changed within picture",
                ));
            }
        }
        if !sh.dependent_slice_segment_flag {
            self.current_ref_list_l0.clear();
            self.current_ref_list_l1.clear();
            if sh.slice_type != SliceType::I {
                let current = None;
                let (l0, l1) =
                    Self::build_ref_pic_lists(&self.current_rps, &self.dpb, &sh, current)?;
                debug_assert!(l0.iter().chain(&l1).all(|p| {
                    (p.width, p.height, p.log2_ctb_size)
                        == (
                            sps.pic_width_in_luma_samples,
                            sps.pic_height_in_luma_samples,
                            sps.ctb_log2_size_y,
                        )
                }));
                self.current_ref_list_l0 = l0;
                self.current_ref_list_l1 = l1;
            }
            let entry = (
                sh.slice_segment_address as i32,
                Self::slice_ref_lists(&self.current_ref_list_l0, &self.current_ref_list_l1),
            );
            if let Some(pic) = self.current_picture.as_mut() {
                pic.slice_ref_pocs.push(entry);
            }
        }
        let pic = self
            .current_picture
            .as_mut()
            .expect("current_picture set above");
        let segment_starts_qp_chain = !sh.dependent_slice_segment_flag
            || slice_starts_tile
            || (wpp_for_init
                && sh
                    .slice_segment_address
                    .is_multiple_of(pic_width_in_ctbs_for_init));
        let ref_list_l0_pocs: Vec<i32> = self.current_ref_list_l0.iter().map(|p| p.poc).collect();
        let ref_list_l1_pocs: Vec<i32> = self.current_ref_list_l1.iter().map(|p| p.poc).collect();
        let collocated_ref = if sh.slice_temporal_mvp_enabled_flag && sh.slice_type != SliceType::I
        {
            let col_list = if sh.collocated_from_l0_flag {
                &self.current_ref_list_l0
            } else {
                &self.current_ref_list_l1
            };
            let col_idx = sh.collocated_ref_idx as usize;
            col_list.get(col_idx).cloned()
        } else {
            None
        };
        let slice_params = crate::media::video_coding::hevc::cu_tree::SliceParams {
            slice_type: sh.slice_type,
            max_num_merge_cand: sh.max_num_merge_cand,
            num_ref_idx_l0_active: sh.num_ref_idx_l0_active_minus1 + 1,
            num_ref_idx_l1_active: if sh.slice_type == SliceType::B {
                sh.num_ref_idx_l1_active_minus1 + 1
            } else {
                0
            },
            mvd_l1_zero_flag: sh.mvd_l1_zero_flag,
            log2_parallel_merge_level: (pps.log2_parallel_merge_level_minus2 + 2) as u8,
            poc: sh.poc,
            ref_pic_list_pocs: [ref_list_l0_pocs, ref_list_l1_pocs],
            ref_pic_list_is_lt: Self::slice_ref_lists(
                &self.current_ref_list_l0,
                &self.current_ref_list_l1,
            )
            .is_long_term,
            picture_slice_ref_lists: pic.slice_ref_pocs.clone(),
            ref_frames_l0: self.current_ref_list_l0.clone(),
            ref_frames_l1: self.current_ref_list_l1.clone(),
            collocated_ref,
            slice_temporal_mvp_enabled_flag: sh.slice_temporal_mvp_enabled_flag,
            collocated_from_l0_flag: sh.collocated_from_l0_flag,
            deblocking_disabled: sh.slice_deblocking_filter_disabled_flag,
            slice_cb_qp_offset: sh.slice_cb_qp_offset,
            slice_cr_qp_offset: sh.slice_cr_qp_offset,
            cu_chroma_qp_offset_enabled_flag: sh.cu_chroma_qp_offset_enabled_flag,
            weighted_pred_flag: (pps.weighted_pred_flag && sh.slice_type == SliceType::P)
                || (pps.weighted_bipred_flag && sh.slice_type == SliceType::B),
            pred_weight_table: sh.pred_weight_table.clone(),
        };
        let recorded_slice_addr = if sh.dependent_slice_segment_flag {
            pic.last_independent_slice_header.slice_segment_address as i32
        } else {
            sh.slice_segment_address as i32
        };
        let job = SliceJob {
            rbsp: nal.rbsp.to_vec(),
            epb_positions: nal.epb_positions.clone(),
            sps: Arc::clone(sps),
            pps: Arc::clone(pps),
            tile_tables: Arc::clone(tile_tables),
            slice_params,
            recorded_slice_addr,
            slice_start_ts,
            slice_starts_tile,
            tile_col_start,
            segment_starts_qp_chain,
            cabac_byte_offset,
            nal_slice_data_start,
            sh: sh.clone(),
        };
        if !sh.dependent_slice_segment_flag {
            pic.last_independent_slice_header = sh.clone();
        }
        pic.last_slice_header = sh;
        pic.side.decode_slice(&job)?;
        Ok(())
    }
    fn update_prev_tid0(&mut self, last_sh: &SliceHeader) {
        let is_tid0 = last_sh.temporal_id == 0
            && !matches!(
                last_sh.nal_unit_type,
                NalUnitType::TrailN
                    | NalUnitType::TsaN
                    | NalUnitType::StsaN
                    | NalUnitType::RadlN
                    | NalUnitType::RadlR
                    | NalUnitType::RaslN
                    | NalUnitType::RaslR
            );
        if is_tid0 {
            self.prev_tid0_poc = last_sh.poc;
        }
    }
    fn finish_picture(&mut self, mut pic: PictureInProgress) -> Result<(), DecodeError> {
        let mut decode = pic.side;
        let sps = self
            .sps
            .as_ref()
            .ok_or(DecodeError::InvalidSyntax("picture without active SPS"))?;
        let pps = self
            .pps
            .as_ref()
            .ok_or(DecodeError::InvalidSyntax("picture without active PPS"))?;
        let last_sh = &pic.last_slice_header;
        let emitted_frame = decode.finish(sps, pps, last_sh)?;
        let last_sh_cloned = last_sh.clone();
        let picture_poc = last_sh_cloned.poc;
        let pic_width = sps.pic_width_in_luma_samples;
        let pic_height = sps.pic_height_in_luma_samples;
        let limits = crate::media::video_coding::hevc::output::OutputLimits::from_sps(sps);
        self.update_prev_tid0(&last_sh_cloned);
        let decoded_pic = with_picture_state!(&mut decode.state, |state| {
            let (y_stride, uv_stride, chroma_shift_w, chroma_shift_h) = (
                state.y_stride,
                state.uv_stride,
                state.chroma_shift_w,
                state.chroma_shift_h,
            );
            let (y, u, v, tab_mvf, log2_min_pu_size, min_pu_width, log2_ctb_size) =
                state.take_planes_and_mvf();
            let mut dp = DecodedPicture::new_with_mvf(
                y,
                u,
                v,
                pic_width,
                pic_height,
                picture_poc,
                tab_mvf,
                log2_min_pu_size,
                min_pu_width,
                log2_ctb_size,
            );
            dp.y_stride = y_stride;
            dp.uv_stride = uv_stride;
            dp.chroma_shift_w = chroma_shift_w;
            dp.chroma_shift_h = chroma_shift_h;
            let _ = dp
                .slice_ref_pic_list_pocs
                .set(std::mem::take(&mut pic.slice_ref_pocs));
            dp.ctb_slice_addr = std::mem::take(&mut state.tab_slice_addr_rs);
            Arc::new(dp)
        });
        self.pool.recycle_state(decode.state);
        decoded_pic.mark(PictureReferenceStatus::ShortTerm);
        decoded_pic.set_output();
        self.dpb.insert(decoded_pic);
        for retired in self.dpb.cleanup_unused() {
            self.pool.recycle_picture(retired);
        }
        let frame = last_sh_cloned.pic_output_flag.then_some(emitted_frame);
        self.output_queue.after_picture(&limits, frame);
        Ok(())
    }
    fn generate_missing_refs(
        rps: &ReferencePictureSets,
        dpb: &mut DecodedPictureBuffer,
        sps: &Sps,
    ) {
        let mut missing: Vec<(i32, PictureReferenceStatus)> = Vec::new();
        for &poc in rps.st_curr_before.iter().chain(&rps.st_curr_after) {
            if dpb.find_st_ref(poc).is_none() {
                missing.push((poc, PictureReferenceStatus::ShortTerm));
            }
        }
        for &poc in &rps.lt_curr {
            let present = dpb
                .pictures()
                .iter()
                .any(|p| p.poc == poc && p.reference_status() == PictureReferenceStatus::LongTerm);
            if !present {
                missing.push((poc, PictureReferenceStatus::LongTerm));
            }
        }
        missing.sort_unstable_by_key(|&(poc, _)| poc);
        missing.dedup_by_key(|&mut (poc, _)| poc);
        for (poc, status) in missing {
            let mut state = new_picture_state(sps);
            let pic = with_picture_state!(&mut state, |st| generated_reference(st, poc));
            pic.mark(status);
            pic.set_output();
            dpb.insert(pic);
        }
        debug_assert!(dpb.len() <= 64, "DPB holds {} pictures", dpb.len());
    }
    fn compute_poc(
        prev_tid0_poc: i32,
        slice_pic_order_cnt_lsb: u32,
        log2_max_pic_order_cnt_lsb: u8,
        irap_no_rasl_output: bool,
    ) -> Option<i32> {
        let max_poc_lsb = 1i32 << log2_max_pic_order_cnt_lsb;
        let prev_poc_lsb = prev_tid0_poc.rem_euclid(max_poc_lsb);
        let prev_poc_msb = prev_tid0_poc - prev_poc_lsb;
        let cur_lsb = slice_pic_order_cnt_lsb as i32;
        let mut poc_msb = if cur_lsb < prev_poc_lsb && (prev_poc_lsb - cur_lsb) >= max_poc_lsb / 2 {
            prev_poc_msb.checked_add(max_poc_lsb)?
        } else if cur_lsb > prev_poc_lsb && (cur_lsb - prev_poc_lsb) > max_poc_lsb / 2 {
            prev_poc_msb.checked_sub(max_poc_lsb)?
        } else {
            prev_poc_msb
        };
        if irap_no_rasl_output {
            poc_msb = 0;
        }
        poc_msb.checked_add(cur_lsb)
    }
    fn derive_rps_from_slice_header_parts(
        sh: &SliceHeader,
        sps_st_ref_pic_sets: &[ShortTermRps],
        log2_max_pic_order_cnt_lsb: u8,
    ) -> Result<ReferencePictureSets, DecodeError> {
        let mut rps = ReferencePictureSets::default();
        if sh.nal_unit_type.is_idr() {
            return Ok(rps);
        }
        let out_of_range = || DecodeError::InvalidSyntax("reference POC out of range");
        let st_ref: Option<&ShortTermRps> = if sh.short_term_ref_pic_set_sps_flag {
            sps_st_ref_pic_sets.get(sh.short_term_ref_pic_set_idx as usize)
        } else {
            sh.short_term_rps.as_ref()
        };
        if let Some(st) = st_ref {
            for (i, delta) in st.delta_poc_s0.iter().enumerate() {
                let ref_poc = sh.poc.checked_add(*delta).ok_or_else(out_of_range)?;
                if st.used_by_curr_pic_s0_flag.get(i).copied().unwrap_or(false) {
                    rps.st_curr_before.push(ref_poc);
                } else {
                    rps.st_foll.push(ref_poc);
                }
            }
            for (i, delta) in st.delta_poc_s1.iter().enumerate() {
                let ref_poc = sh.poc.checked_add(*delta).ok_or_else(out_of_range)?;
                if st.used_by_curr_pic_s1_flag.get(i).copied().unwrap_or(false) {
                    rps.st_curr_after.push(ref_poc);
                } else {
                    rps.st_foll.push(ref_poc);
                }
            }
        }
        let max_poc_lsb = 1i32 << log2_max_pic_order_cnt_lsb;
        let cur_poc = sh.poc;
        let cur_poc_lsb = sh.slice_pic_order_cnt_lsb as i32;
        let num_lt_sps = sh.long_term_rps.num_long_term_sps;
        let mut prev_delta_msb: i64 = 0;
        for (i, poc_lsb) in sh.long_term_rps.poc_lsb_lt.iter().enumerate() {
            let msb_present = sh
                .long_term_rps
                .delta_poc_msb_present_flag
                .get(i)
                .copied()
                .unwrap_or(false);
            let ref_poc = if msb_present {
                let raw_delta = sh
                    .long_term_rps
                    .delta_poc_msb_cycle_lt
                    .get(i)
                    .copied()
                    .unwrap_or(0) as i64;
                let delta = if i > 0 && i != num_lt_sps {
                    raw_delta + prev_delta_msb
                } else {
                    raw_delta
                };
                prev_delta_msb = delta;
                i32::try_from(
                    *poc_lsb as i64 + cur_poc as i64
                        - delta * max_poc_lsb as i64
                        - cur_poc_lsb as i64,
                )
                .map_err(|_| out_of_range())?
            } else {
                *poc_lsb as i32
            };
            let used = sh
                .long_term_rps
                .used_by_curr_pic_lt_flag
                .get(i)
                .copied()
                .unwrap_or(false);
            if used {
                rps.lt_curr.push(ref_poc);
            } else {
                rps.lt_foll.push(ref_poc);
            }
            rps.lt_poc_msb_present.push(msb_present);
        }
        Ok(rps)
    }
    fn activate_parameter_sets(
        &mut self,
        nal: &NalUnit<'_>,
        nut: NalUnitType,
    ) -> Result<(), DecodeError> {
        let mut r = crate::media::video_coding::hevc::bitstream::BitstreamReader::new(&nal.rbsp);
        r.read_bit()?;
        if nut.is_irap() {
            r.read_bit()?;
        }
        let pps_id = r.read_ue()?;
        if !self.parameter_sets_changed && self.active_pps_id == Some(pps_id) {
            return Ok(());
        }
        let pps = match self.pps_table.get(pps_id as usize).and_then(Option::as_ref) {
            Some(Ok(pps)) => pps.clone(),
            Some(Err(e)) => return Err(e.clone()),
            None => return Err(DecodeError::InvalidSyntax("slice refers to a missing PPS")),
        };
        let sps_id = pps.pps_seq_parameter_set_id;
        let sps = match self.sps_table.get(sps_id as usize).and_then(Option::as_ref) {
            Some(Ok(sps)) => sps.clone(),
            Some(Err(e)) => return Err(e.clone()),
            None => return Err(DecodeError::InvalidSyntax("PPS refers to a missing SPS")),
        };
        let format = |s: &Sps| {
            (
                (s.bit_depth_luma, s.bit_depth_chroma, s.chroma_format_idc),
                (s.pic_width_in_luma_samples, s.pic_height_in_luma_samples),
                (s.ctb_log2_size_y, s.min_cb_log2_size_y),
            )
        };
        let old_format = self.sps.as_deref().map(format);
        if old_format.is_some() && old_format != Some(format(&sps)) {
            self.dpb.clear();
            self.current_picture = None;
        }
        self.sps = Some(Arc::new(sps));
        self.pps = Some(Arc::new(pps));
        self.tile_tables = None;
        self.active_sps_id = Some(sps_id);
        self.active_pps_id = Some(pps_id);
        self.parameter_sets_changed = false;
        Ok(())
    }
    fn slice_ref_lists(
        l0: &[Arc<DecodedPicture>],
        l1: &[Arc<DecodedPicture>],
    ) -> crate::media::video_coding::hevc::dpb::SliceRefLists {
        let pocs = |l: &[Arc<DecodedPicture>]| l.iter().map(|p| p.poc).collect::<Vec<i32>>();
        let lt = |l: &[Arc<DecodedPicture>]| {
            l.iter()
                .map(|p| p.reference_status() == PictureReferenceStatus::LongTerm)
                .collect::<Vec<bool>>()
        };
        crate::media::video_coding::hevc::dpb::SliceRefLists {
            pocs: [pocs(l0), pocs(l1)],
            is_long_term: [lt(l0), lt(l1)],
        }
    }
    fn build_ref_pic_lists(
        rps: &ReferencePictureSets,
        dpb: &DecodedPictureBuffer,
        sh: &SliceHeader,
        current: Option<&Arc<DecodedPicture>>,
    ) -> Result<RefPicLists, DecodeError> {
        let num_poc_total_curr = rps.num_poc_total_curr();
        let active_l0 = sh.num_ref_idx_l0_active_minus1 as usize + 1;
        let num_rps_curr_temp_list0 = active_l0.max(num_poc_total_curr);
        let temp0 = build_ref_pic_list_temp0(rps, num_rps_curr_temp_list0);
        let l0_pocs = apply_ref_pic_list_modification(
            &temp0,
            sh.ref_pic_list_modification
                .ref_pic_list_modification_flag_l0,
            &sh.ref_pic_list_modification.list_entry_l0,
            active_l0,
        )?;
        let l0 = resolve_ref_pics(dpb, &l0_pocs, current)?;
        let l1 = if sh.slice_type == SliceType::B {
            let active_l1 = sh.num_ref_idx_l1_active_minus1 as usize + 1;
            let num_rps_curr_temp_list1 = active_l1.max(num_poc_total_curr);
            let temp1 = build_ref_pic_list_temp1(rps, num_rps_curr_temp_list1);
            let l1_pocs = apply_ref_pic_list_modification(
                &temp1,
                sh.ref_pic_list_modification
                    .ref_pic_list_modification_flag_l1,
                &sh.ref_pic_list_modification.list_entry_l1,
                active_l1,
            )?;
            resolve_ref_pics(dpb, &l1_pocs, current)?
        } else {
            Vec::new()
        };
        Ok((l0, l1))
    }
    pub(crate) fn apply_rps_marking(
        rps: &mut ReferencePictureSets,
        dpb: &DecodedPictureBuffer,
        log2_max_pic_order_cnt_lsb: u8,
    ) {
        let max_poc_lsb = 1i32 << log2_max_pic_order_cnt_lsb;
        dpb.unmark_all_references();
        let st_pocs = rps
            .st_curr_before
            .iter()
            .chain(&rps.st_curr_after)
            .chain(&rps.st_foll);
        for &poc in st_pocs {
            if let Some(pic) = dpb.find_by_poc(poc) {
                pic.mark(PictureReferenceStatus::ShortTerm);
            }
        }
        let n_curr = rps.lt_curr.len();
        let lt_all: Vec<i32> = rps.lt_curr.iter().chain(&rps.lt_foll).copied().collect();
        for (idx, &poc_or_lsb) in lt_all.iter().enumerate() {
            let use_msb = rps.lt_poc_msb_present.get(idx).copied().unwrap_or(false);
            for pic in dpb.pictures() {
                if pic.reference_status() == PictureReferenceStatus::ShortTerm {
                    continue; // ST takes priority
                }
                let matches = if use_msb {
                    pic.poc == poc_or_lsb
                } else {
                    pic.poc.rem_euclid(max_poc_lsb) == poc_or_lsb
                };
                if matches {
                    pic.mark(PictureReferenceStatus::LongTerm);
                    if idx < n_curr {
                        rps.lt_curr[idx] = pic.poc;
                    } else {
                        rps.lt_foll[idx - n_curr] = pic.poc;
                    }
                    break;
                }
            }
        }
    }
}
