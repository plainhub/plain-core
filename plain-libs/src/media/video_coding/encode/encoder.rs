// Adapted from h264r-encoder 0.2.0 for in-process video conversion (see SOURCE.json).
use super::params::{FRAME_BITS, POC_BITS};
use crate::media::video_coding::avc::bits::BitWriter;
use crate::media::video_coding::avc::deblock::BlockDeblockInfo;
use crate::media::video_coding::avc::error::{Error, Result};
use crate::media::video_coding::avc::frame::{FrameBuf, FrameView};
use crate::media::video_coding::encode::config::EncoderConfig;
use crate::media::video_coding::encode::cost::satd_16x16;
use crate::media::video_coding::encode::me::search_16x16;
use crate::media::video_coding::encode::rate_control::RateController;
#[derive(Debug)]
pub struct Encoder {
    config: EncoderConfig,
    rc: RateController,
    frame_index: u64,
    frame_num: u32,
    idr_pic_id: u32,
    ref_frame: Option<FrameBuf>,
}
impl Encoder {
    pub fn new(config: EncoderConfig) -> Result<Self> {
        config.validate()?;
        let rc = RateController::default();
        Ok(Self {
            config,
            rc,
            frame_index: 0,
            frame_num: 0,
            idr_pic_id: 0,
            ref_frame: None,
        })
    }
    pub fn config_record(&self) -> Result<Vec<u8>> {
        super::params::config_record(&self.config)
    }
    pub fn encode(&mut self, frame: FrameView<'_>) -> Result<(Vec<u8>, bool)> {
        if frame.width != self.config.width || frame.height != self.config.height {
            return Err(Error::InvalidFrame {
                field: "dimensions",
                value: frame.width as usize,
                reason: "frame dimensions do not match EncoderConfig",
            });
        }
        let src = &FrameBuf::from_view(frame)?;
        let is_idr = self.frame_index.is_multiple_of(60);
        if is_idr {
            self.frame_num = 0;
        }
        let poc_lsb = (self.frame_num * 2) % (1 << POC_BITS);
        let frame_satd = estimate_frame_satd(src, self.ref_frame.as_ref());
        let qp = self.rc.choose_qp(frame_satd, is_idr);
        let mut recon = FrameBuf::new(self.config.width, self.config.height)?;
        let slice_nal = if is_idr {
            let nal = crate::media::video_coding::encode::cabac_mb::encode_i_slice_cabac(
                src,
                &mut recon,
                self.idr_pic_id,
                qp,
            );
            self.idr_pic_id = (self.idr_pic_id + 1) & 1;
            nal
        } else {
            let ref_pic = self.ref_frame.as_ref().ok_or(Error::InvalidState {
                operation: "encode_p_slice",
                reason: "missing reference frame",
            })?;
            crate::media::video_coding::encode::cabac_mb::encode_p_slice_cabac(
                src,
                ref_pic,
                &mut recon,
                self.frame_num,
                poc_lsb,
                qp,
            )
        };
        let len = u32::try_from(slice_nal.len()).map_err(|_| Error::InvalidValue {
            field: "nal_length",
            value: slice_nal.len() as i64,
            reason: "exceeds length_size capacity",
        })?;
        let mut data = Vec::with_capacity(4 + slice_nal.len());
        data.extend_from_slice(&len.to_be_bytes());
        data.extend_from_slice(&slice_nal);

        self.frame_index += 1;
        self.frame_num = (self.frame_num + 1) % (1 << FRAME_BITS);
        self.ref_frame = Some(recon);
        Ok((data, is_idr))
    }
}
fn estimate_frame_satd(src: &FrameBuf, prev: Option<&FrameBuf>) -> u64 {
    let mb_w = src.coded_width / 16;
    let mb_h = src.coded_height / 16;
    let src_stride = src.y_stride();
    let mut total = 0u64;
    let flat = [128u8; 256];
    for mb_y in 0..mb_h {
        for mb_x in 0..mb_w {
            let off = mb_y * 16 * src_stride + mb_x * 16;
            let cost = if let Some(p) = prev {
                let p_stride = p.y_stride();
                let p_off = mb_y * 16 * p_stride + mb_x * 16;
                satd_16x16(&src.y[off..], src_stride, &p.y[p_off..], p_stride)
            } else {
                satd_16x16(&src.y[off..], src_stride, &flat, 16)
            };
            total += u64::from(cost);
        }
    }
    total
}
pub(crate) struct EncState {
    pub(crate) mb_w: usize,
    pub(crate) mb_h: usize,
    pub(crate) nz_luma: Vec<u8>,
    pub(crate) nz_cb: Vec<u8>,
    pub(crate) nz_cr: Vec<u8>,
    pub(crate) deblock_info: Vec<BlockDeblockInfo>,
    pub(crate) mv_l0: Vec<[i16; 2]>,
    pub(crate) ref_idx_l0: Vec<i8>,
    pub(crate) mv_l1: Vec<[i16; 2]>,
    pub(crate) ref_idx_l1: Vec<i8>,
    pub(crate) mb_skip: Vec<bool>,
    pub(crate) mb_is_direct: Vec<bool>,
    pub(crate) mb_is_intra: Vec<bool>,
    pub(crate) mb_is_i_nxn: Vec<bool>,
    pub(crate) mb_transform_8x8: Vec<bool>,
    pub(crate) intra_4x4_mode: Vec<u8>,
    pub(crate) intra_chroma_mode: Vec<u8>,
    pub(crate) mb_cbp: Vec<u8>,
    pub(crate) mvd_l0: Vec<[i16; 2]>,
    pub(crate) mvd_l1: Vec<[i16; 2]>,
    pub(crate) cbf_luma_dc: Vec<bool>,
    pub(crate) cbf_luma_ac: Vec<bool>,
    pub(crate) cbf_cb_dc: Vec<bool>,
    pub(crate) cbf_cr_dc: Vec<bool>,
    pub(crate) cbf_cb_ac: Vec<bool>,
    pub(crate) cbf_cr_ac: Vec<bool>,
    pub(crate) prev_qp_delta_nz: bool,
}
impl EncState {
    pub(crate) fn new(mb_w: usize, mb_h: usize) -> Self {
        let total_mbs = mb_w * mb_h;
        let b4 = (mb_w * 4) * (mb_h * 4);
        let bc = (mb_w * 2) * (mb_h * 2);
        Self {
            mb_w,
            mb_h,
            nz_luma: vec![0; b4],
            nz_cb: vec![0; bc],
            nz_cr: vec![0; bc],
            deblock_info: vec![BlockDeblockInfo::default(); b4],
            mv_l0: vec![[0, 0]; b4],
            ref_idx_l0: vec![-1; b4],
            mv_l1: vec![[0, 0]; b4],
            ref_idx_l1: vec![-1; b4],
            mb_skip: vec![false; total_mbs],
            mb_is_direct: vec![false; total_mbs],
            mb_is_intra: vec![false; total_mbs],
            mb_is_i_nxn: vec![false; total_mbs],
            mb_transform_8x8: vec![false; total_mbs],
            intra_4x4_mode: vec![2; b4],
            intra_chroma_mode: vec![0; total_mbs],
            mb_cbp: vec![0; total_mbs],
            mvd_l0: vec![[0, 0]; b4],
            mvd_l1: vec![[0, 0]; b4],
            cbf_luma_dc: vec![false; total_mbs],
            cbf_luma_ac: vec![false; b4],
            cbf_cb_dc: vec![false; total_mbs],
            cbf_cr_dc: vec![false; total_mbs],
            cbf_cb_ac: vec![false; bc],
            cbf_cr_ac: vec![false; bc],
            prev_qp_delta_nz: false,
        }
    }
    #[inline]
    pub(crate) fn b4_idx(&self, bx: usize, by: usize) -> usize {
        by * (self.mb_w * 4) + bx
    }
    #[inline]
    pub(crate) fn bc_idx(&self, bx: usize, by: usize) -> usize {
        by * (self.mb_w * 2) + bx
    }
    #[inline]
    pub(crate) fn clear_block_motion(&mut self, idx: usize) {
        self.ref_idx_l0[idx] = -1;
        self.mv_l0[idx] = [0, 0];
        self.mvd_l0[idx] = [0, 0];
        self.ref_idx_l1[idx] = -1;
        self.mv_l1[idx] = [0, 0];
        self.mvd_l1[idx] = [0, 0];
    }
    pub(crate) fn mvp_16x16(&self, mb_x: usize, mb_y: usize) -> [i16; 2] {
        self.mvp_16x16_list(&self.mv_l0, &self.ref_idx_l0, mb_x, mb_y, 0)
    }
    pub(crate) fn neighbor_b4_abc(
        &self,
        mb_x: usize,
        mb_y: usize,
    ) -> (Option<usize>, Option<usize>, Option<usize>) {
        let bx = mb_x * 4;
        let by = mb_y * 4;
        let a = (bx > 0).then(|| self.b4_idx(bx - 1, by));
        let b = (by > 0).then(|| self.b4_idx(bx, by - 1));
        let c = if by > 0 && bx + 4 < self.mb_w * 4 {
            Some(self.b4_idx(bx + 4, by - 1))
        } else if by > 0 && bx > 0 {
            Some(self.b4_idx(bx - 1, by - 1))
        } else {
            None
        };
        (a, b, c)
    }
    pub(crate) fn mvp_16x16_list(
        &self,
        mv_list: &[[i16; 2]],
        ref_idx_list: &[i8],
        mb_x: usize,
        mb_y: usize,
        ref_idx: i8,
    ) -> [i16; 2] {
        let (a_idx, b_idx, c_idx) = self.neighbor_b4_abc(mb_x, mb_y);
        let a = a_idx.map(|idx| (mv_list[idx], ref_idx_list[idx]));
        let b = b_idx.map(|idx| (mv_list[idx], ref_idx_list[idx]));
        let c = c_idx.map(|idx| (mv_list[idx], ref_idx_list[idx]));
        let mut matched_mv = [0i16; 2];
        let mut match_count = 0usize;
        for n in [a, b, c].into_iter().flatten() {
            if n.1 == ref_idx {
                matched_mv = n.0;
                match_count += 1;
            }
        }
        if match_count == 1 {
            return matched_mv;
        }
        if b.is_none() && c.is_none() {
            return a.map_or([0, 0], |x| x.0);
        }
        let va = a.map_or([0, 0], |x| x.0);
        let vb = b.map_or([0, 0], |x| x.0);
        let vc = c.map_or([0, 0], |x| x.0);
        [
            va[0].max(vb[0]).min(vc[0].max(va[0].min(vb[0]))),
            va[1].max(vb[1]).min(vc[1].max(va[1].min(vb[1]))),
        ]
    }
}
pub(crate) fn write_i_slice_header(w: &mut BitWriter, idr_pic_id: u32, qp: u8) {
    w.write_ue(0); // first_mb_in_slice
    w.write_ue(2); // slice_type = I
    w.write_ue(0);
    w.write_bits(0, FRAME_BITS); // frame_num = 0
    w.write_ue(idr_pic_id);
    w.write_bits(0, POC_BITS); // poc_lsb = 0
    w.write_bit(false); // no_output_of_prior_pics_flag
    w.write_bit(false); // long_term_reference_flag
    w.write_se(i32::from(qp) - 26); // slice_qp_delta
    w.write_ue(0); // disable_deblocking_filter_idc = 0
    w.write_se(0); // slice_alpha_c0_offset_div2
    w.write_se(0); // slice_beta_offset_div2
}
pub(crate) fn write_p_slice_header(w: &mut BitWriter, frame_num: u32, poc_lsb: u32, qp: u8) {
    w.write_ue(0); // first_mb_in_slice
    w.write_ue(0); // slice_type = P
    w.write_ue(0);
    w.write_bits(frame_num, FRAME_BITS);
    w.write_bits(poc_lsb, POC_BITS);
    w.write_bit(false); // num_ref_idx_active_override_flag
    w.write_bit(false); // ref_pic_list_modification_flag_l0
    w.write_bit(false); // adaptive_ref_pic_marking_mode_flag (sliding window)
    w.write_ue(0); // cabac_init_idc
    w.write_se(i32::from(qp) - 26);
    w.write_ue(0); // disable_deblocking_filter_idc = 0
    w.write_se(0);
    w.write_se(0);
}
pub(crate) fn compute_deterministic_mvs(
    src: &FrameBuf,
    ref_pic: &FrameBuf,
    mb_w: usize,
    mb_h: usize,
    qp: u8,
) -> Vec<[i16; 2]> {
    let mut mvs = Vec::with_capacity(mb_w * mb_h);
    for mb_y in 0..mb_h {
        for mb_x in 0..mb_w {
            mvs.push(search_16x16(src, ref_pic, mb_x, mb_y, [0, 0], qp).mv);
        }
    }
    mvs
}
