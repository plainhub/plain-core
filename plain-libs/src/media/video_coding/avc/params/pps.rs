// Adapted from h264r-common 0.2.0 for in-process video conversion (see SOURCE.json).
use crate::media::video_coding::avc::bits::BitWriter;

use crate::media::video_coding::avc::params::sps::ScalingLists;
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pps {
    pub id: u8,
    pub sps_id: u8,
    pub entropy_coding_mode_flag: bool,
    pub pic_order_present_flag: bool,
    pub num_ref_idx_l0_default_active_minus1: u8,
    pub num_ref_idx_l1_default_active_minus1: u8,
    pub weighted_pred_flag: bool,
    pub weighted_bipred_idc: u8,
    pub pic_init_qp_minus26: i8,
    pub pic_init_qs_minus26: i8,
    pub chroma_qp_index_offset: i8,
    pub deblocking_filter_control_present_flag: bool,
    pub constrained_intra_pred_flag: bool,
    pub redundant_pic_cnt_present_flag: bool,
    pub transform_8x8_mode_flag: bool,
    pub second_chroma_qp_index_offset: i8,
    pub scaling_lists: Option<ScalingLists>,
}
impl Pps {
    #[must_use]
    pub fn write_rbsp(&self) -> Vec<u8> {
        let mut w = BitWriter::with_capacity(32);
        w.write_ue(u32::from(self.id));
        w.write_ue(u32::from(self.sps_id));
        w.write_bit(self.entropy_coding_mode_flag);
        w.write_bit(self.pic_order_present_flag);
        w.write_ue(0); // num_slice_groups_minus1 = 0
        w.write_ue(u32::from(self.num_ref_idx_l0_default_active_minus1));
        w.write_ue(u32::from(self.num_ref_idx_l1_default_active_minus1));
        w.write_bit(self.weighted_pred_flag);
        w.write_bits(u32::from(self.weighted_bipred_idc & 0x03), 2);
        w.write_se(i32::from(self.pic_init_qp_minus26));
        w.write_se(i32::from(self.pic_init_qs_minus26));
        w.write_se(i32::from(self.chroma_qp_index_offset));
        w.write_bit(self.deblocking_filter_control_present_flag);
        w.write_bit(self.constrained_intra_pred_flag);
        w.write_bit(self.redundant_pic_cnt_present_flag);
        if self.transform_8x8_mode_flag
            || self.second_chroma_qp_index_offset != self.chroma_qp_index_offset
        {
            w.write_bit(self.transform_8x8_mode_flag);
            w.write_bit(false); // pic_scaling_matrix_present_flag
            w.write_se(i32::from(self.second_chroma_qp_index_offset));
        }
        w.write_rbsp_trailing_bits();
        w.into_bytes()
    }
}
