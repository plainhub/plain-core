// Adapted from h264r-common 0.2.0 for in-process video conversion (see SOURCE.json).
use crate::media::video_coding::avc::bits::BitWriter;

use crate::media::video_coding::avc::params::Vui;
use crate::media::video_coding::avc::tables::scan::{FLAT_SCALING_4X4, FLAT_SCALING_8X8};
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScalingLists {
    pub scaling_4x4: [[u8; 16]; 6],
    pub scaling_8x8: [[u8; 64]; 2],
}
impl ScalingLists {
    #[must_use]
    pub const fn flat() -> Self {
        Self {
            scaling_4x4: [FLAT_SCALING_4X4; 6],
            scaling_8x8: [FLAT_SCALING_8X8; 2],
        }
    }
}
impl Default for ScalingLists {
    fn default() -> Self {
        Self::flat()
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct CropRect {
    pub left: u32,
    pub right: u32,
    pub top: u32,
    pub bottom: u32,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sps {
    pub profile_idc: u8,
    pub constraint_flags: u8,
    pub level_idc: u8,
    pub id: u8,
    pub log2_max_frame_num_minus4: u8,
    pub pic_order_cnt_type: u8,
    pub log2_max_pic_order_cnt_lsb_minus4: u8,
    pub delta_pic_order_always_zero_flag: bool,
    pub offset_for_non_ref_pic: i32,
    pub offset_for_top_to_bottom_field: i32,
    pub offset_for_ref_frame: Vec<i32>,
    pub max_num_ref_frames: u8,
    pub gaps_in_frame_num_allowed: bool,
    pub width_in_mbs: u32,
    pub height_in_mbs: u32,
    pub direct_8x8_inference_flag: bool,
    pub crop: CropRect,
    pub scaling_matrix_present: bool,
    pub scaling_lists: ScalingLists,
    pub vui: Option<Vui>,
}
impl Sps {
    #[must_use]
    pub const fn max_frame_num(&self) -> u32 {
        1u32 << (self.log2_max_frame_num_minus4 + 4)
    }
    #[must_use]
    pub const fn max_pic_order_cnt_lsb(&self) -> u32 {
        1u32 << (self.log2_max_pic_order_cnt_lsb_minus4 + 4)
    }
    #[must_use]
    pub fn write_rbsp(&self) -> Vec<u8> {
        let mut w = BitWriter::with_capacity(64);
        w.write_bits(u32::from(self.profile_idc), 8);
        w.write_bits(u32::from(self.constraint_flags), 8);
        w.write_bits(u32::from(self.level_idc), 8);
        w.write_ue(u32::from(self.id));
        if self.profile_idc == 100 {
            w.write_ue(1); // chroma_format_idc = 4:2:0
            w.write_ue(0); // bit_depth_luma_minus8
            w.write_ue(0); // bit_depth_chroma_minus8
            w.write_bit(false); // qpprime_y_zero_transform_bypass_flag
            w.write_bit(false); // seq_scaling_matrix_present_flag (flat lists)
        }
        w.write_ue(u32::from(self.log2_max_frame_num_minus4));
        w.write_ue(u32::from(self.pic_order_cnt_type));
        if self.pic_order_cnt_type == 0 {
            w.write_ue(u32::from(self.log2_max_pic_order_cnt_lsb_minus4));
        } else if self.pic_order_cnt_type == 1 {
            w.write_bit(self.delta_pic_order_always_zero_flag);
            w.write_se(self.offset_for_non_ref_pic);
            w.write_se(self.offset_for_top_to_bottom_field);
            w.write_ue(self.offset_for_ref_frame.len() as u32);
            for &off in &self.offset_for_ref_frame {
                w.write_se(off);
            }
        }
        w.write_ue(u32::from(self.max_num_ref_frames));
        w.write_bit(self.gaps_in_frame_num_allowed);
        w.write_ue(self.width_in_mbs.saturating_sub(1));
        w.write_ue(self.height_in_mbs.saturating_sub(1));
        w.write_bit(true); // frame_mbs_only_flag = 1 (progressive)
        w.write_bit(self.direct_8x8_inference_flag);
        let has_crop = self.crop.left != 0
            || self.crop.right != 0
            || self.crop.top != 0
            || self.crop.bottom != 0;
        w.write_bit(has_crop);
        if has_crop {
            w.write_ue(self.crop.left / 2);
            w.write_ue(self.crop.right / 2);
            w.write_ue(self.crop.top / 2);
            w.write_ue(self.crop.bottom / 2);
        }
        if let Some(ref vui) = self.vui {
            w.write_bit(true);
            vui.write(&mut w);
        } else {
            w.write_bit(false);
        }
        w.write_rbsp_trailing_bits();
        w.into_bytes()
    }
}
