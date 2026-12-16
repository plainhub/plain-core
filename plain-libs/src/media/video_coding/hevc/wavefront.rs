// Adapted from rust_h265 0.4.1 for in-process video conversion (see SOURCE.json).
use crate::media::video_coding::hevc::cabac::{CabacContexts, CabacReader};
use crate::media::video_coding::hevc::cu_tree::{
    PictureState, SliceParams, decode_coding_quadtree,
};
use crate::media::video_coding::hevc::error::DecodeError;
use crate::media::video_coding::hevc::pixel::Pixel;
use crate::media::video_coding::hevc::pps::Pps;
use crate::media::video_coding::hevc::slice::SliceHeader;
use crate::media::video_coding::hevc::sps::Sps;
pub(crate) struct SliceContext<'a> {
    pub sps: &'a Sps,
    pub pps: &'a Pps,
    pub sh: &'a SliceHeader,
    pub slice_params: &'a SliceParams,
    pub recorded_slice_addr: i32,
}
pub(crate) fn decode_ctb<P: Pixel>(
    cabac: &mut CabacReader,
    contexts: &mut CabacContexts,
    state: &mut PictureState<P>,
    ctx: &SliceContext,
    ctb_addr_rs: u32,
    ctb_addr_ts: u32,
) -> Result<bool, DecodeError> {
    let (sps, sh) = (ctx.sps, ctx.sh);
    let w = sps.pic_width_in_ctbs_y();
    let ctb_size = 1u32 << sps.ctb_log2_size_y;
    let (col, row) = (ctb_addr_rs % w, ctb_addr_rs / w);
    let rs = ctb_addr_rs as usize;
    state.tab_slice_addr_rs[rs] = ctx.recorded_slice_addr;
    state.tab_ctb_ts[rs] = ctb_addr_ts;
    state.tab_deblock_offsets[rs] = (
        (sh.slice_beta_offset_div2 * 2) as i8,
        (sh.slice_tc_offset_div2 * 2) as i8,
    );
    state.filter_slice_edges[rs] = sh.slice_loop_filter_across_slices_enabled_flag;
    crate::media::video_coding::hevc::sao::decode_sao_param(
        cabac,
        contexts,
        state,
        sps,
        ctx.pps,
        sh,
        col as usize,
        row as usize,
    );
    let result = decode_coding_quadtree(
        cabac,
        contexts,
        state,
        sps,
        ctx.pps,
        sh.slice_qp_y,
        ctx.slice_params,
        col * ctb_size,
        row * ctb_size,
        sps.ctb_log2_size_y,
        0,
    );
    if result.is_err() {
        state.tab_slice_addr_rs[rs] = -1;
    }
    result
}
