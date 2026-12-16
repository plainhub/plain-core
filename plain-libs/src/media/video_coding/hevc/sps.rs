// Adapted from rust_h265 0.4.1 for in-process video conversion (see SOURCE.json).
use crate::media::video_coding::hevc::bitstream::BitstreamReader;
use crate::media::video_coding::hevc::error::DecodeError;
use crate::media::video_coding::hevc::profile_tier_level::parse_profile_tier_level;
use crate::media::video_coding::hevc::scaling_list::{ScalingList, parse_scaling_list_data};
#[derive(Debug, Clone, Default)]
pub struct ShortTermRps {
    pub num_negative_pics: usize,
    pub num_positive_pics: usize,
    pub delta_poc_s0: Vec<i32>,
    pub delta_poc_s1: Vec<i32>,
    pub used_by_curr_pic_s0_flag: Vec<bool>,
    pub used_by_curr_pic_s1_flag: Vec<bool>,
}
impl ShortTermRps {
    pub fn num_delta_pocs(&self) -> usize {
        self.num_negative_pics + self.num_positive_pics
    }
}
pub const MAX_SHORT_TERM_REF_PIC_SETS: usize = 64;
pub const MAX_LONG_TERM_REF_PICS_SPS: usize = 32;
pub fn parse_st_ref_pic_set(
    r: &mut BitstreamReader,
    st_rps_idx: usize,
    num_short_term_ref_pic_sets: usize,
    prev_rps_sets: &[ShortTermRps],
) -> Result<ShortTermRps, DecodeError> {
    let inter_ref_pic_set_prediction_flag = if st_rps_idx != 0 {
        r.read_bit()? == 1
    } else {
        false
    };
    if inter_ref_pic_set_prediction_flag {
        let delta_idx_minus1 = if st_rps_idx == num_short_term_ref_pic_sets {
            r.read_ue()?
        } else {
            0
        };
        let delta_idx = (delta_idx_minus1 + 1) as usize;
        if delta_idx > st_rps_idx {
            return Err(DecodeError::InvalidSyntax(
                "st_ref_pic_set: delta_idx_minus1 too large",
            ));
        }
        let ref_rps_idx = st_rps_idx - delta_idx;
        let ref_rps = prev_rps_sets
            .get(ref_rps_idx)
            .ok_or(DecodeError::InvalidSyntax(
                "st_ref_pic_set: ref_rps_idx out of range",
            ))?
            .clone();
        let delta_rps_sign = r.read_bit()? == 1;
        let abs_delta_rps_minus1 = r.read_ue()?;
        if abs_delta_rps_minus1 >= 32768 {
            return Err(DecodeError::InvalidSyntax(
                "st_ref_pic_set: abs_delta_rps_minus1 out of range",
            ));
        }
        let delta_rps: i32 = if delta_rps_sign {
            -((abs_delta_rps_minus1 + 1) as i32)
        } else {
            (abs_delta_rps_minus1 + 1) as i32
        };
        let ref_num_delta_pocs = ref_rps.num_delta_pocs();
        let mut used_by_curr_pic_flag = Vec::with_capacity(ref_num_delta_pocs + 1);
        let mut use_delta_flag = Vec::with_capacity(ref_num_delta_pocs + 1);
        for _ in 0..=ref_num_delta_pocs {
            let used = r.read_bit()? == 1;
            used_by_curr_pic_flag.push(used);
            if !used {
                use_delta_flag.push(r.read_bit()? == 1);
            } else {
                use_delta_flag.push(true);
            }
        }
        let mut delta_poc_s0: Vec<i32> = Vec::new();
        let mut delta_poc_s1: Vec<i32> = Vec::new();
        let mut used_s0: Vec<bool> = Vec::new();
        let mut used_s1: Vec<bool> = Vec::new();
        let ref_num_neg = ref_rps.num_negative_pics;
        let ref_num_pos = ref_rps.num_positive_pics;
        let mut ref_flat: Vec<i32> = Vec::with_capacity(ref_num_delta_pocs);
        for d in ref_rps.delta_poc_s0.iter().rev() {
            ref_flat.push(*d);
        }
        for d in ref_rps.delta_poc_s1.iter() {
            ref_flat.push(*d);
        }
        for j in (0..ref_num_pos).rev() {
            let d_poc = ref_rps.delta_poc_s1[j] + delta_rps;
            if d_poc < 0 && use_delta_flag[ref_num_neg + j] {
                delta_poc_s0.push(d_poc);
                used_s0.push(used_by_curr_pic_flag[ref_num_neg + j]);
            }
        }
        if delta_rps < 0 && use_delta_flag[ref_num_delta_pocs] {
            delta_poc_s0.push(delta_rps);
            used_s0.push(used_by_curr_pic_flag[ref_num_delta_pocs]);
        }
        for j in 0..ref_num_neg {
            let d_poc = ref_rps.delta_poc_s0[j] + delta_rps;
            if d_poc < 0 && use_delta_flag[j] {
                delta_poc_s0.push(d_poc);
                used_s0.push(used_by_curr_pic_flag[j]);
            }
        }
        for j in (0..ref_num_neg).rev() {
            let d_poc = ref_rps.delta_poc_s0[j] + delta_rps;
            if d_poc > 0 && use_delta_flag[j] {
                delta_poc_s1.push(d_poc);
                used_s1.push(used_by_curr_pic_flag[j]);
            }
        }
        if delta_rps > 0 && use_delta_flag[ref_num_delta_pocs] {
            delta_poc_s1.push(delta_rps);
            used_s1.push(used_by_curr_pic_flag[ref_num_delta_pocs]);
        }
        for j in 0..ref_num_pos {
            let d_poc = ref_rps.delta_poc_s1[j] + delta_rps;
            if d_poc > 0 && use_delta_flag[ref_num_neg + j] {
                delta_poc_s1.push(d_poc);
                used_s1.push(used_by_curr_pic_flag[ref_num_neg + j]);
            }
        }
        if delta_poc_s0.len() > 16 || delta_poc_s1.len() > 16 {
            return Err(DecodeError::InvalidSyntax(
                "st_ref_pic_set: too many reference pictures",
            ));
        }
        Ok(ShortTermRps {
            num_negative_pics: delta_poc_s0.len(),
            num_positive_pics: delta_poc_s1.len(),
            delta_poc_s0,
            delta_poc_s1,
            used_by_curr_pic_s0_flag: used_s0,
            used_by_curr_pic_s1_flag: used_s1,
        })
    } else {
        let num_negative_pics = r.read_ue()? as usize;
        let num_positive_pics = r.read_ue()? as usize;
        if num_negative_pics > 16 || num_positive_pics > 16 {
            return Err(DecodeError::InvalidSyntax(
                "st_ref_pic_set: too many reference pictures",
            ));
        }
        let mut delta_poc_s0 = Vec::with_capacity(num_negative_pics);
        let mut used_by_curr_pic_s0_flag = Vec::with_capacity(num_negative_pics);
        let mut prev: i32 = 0;
        for _ in 0..num_negative_pics {
            let delta_poc_s0_minus1 = r.read_ue()?;
            if delta_poc_s0_minus1 >= 32768 {
                return Err(DecodeError::InvalidSyntax(
                    "st_ref_pic_set: delta_poc_s0_minus1 out of range",
                ));
            }
            prev -= (delta_poc_s0_minus1 + 1) as i32;
            delta_poc_s0.push(prev);
            used_by_curr_pic_s0_flag.push(r.read_bit()? == 1);
        }
        let mut delta_poc_s1 = Vec::with_capacity(num_positive_pics);
        let mut used_by_curr_pic_s1_flag = Vec::with_capacity(num_positive_pics);
        let mut prev: i32 = 0;
        for _ in 0..num_positive_pics {
            let delta_poc_s1_minus1 = r.read_ue()?;
            if delta_poc_s1_minus1 >= 32768 {
                return Err(DecodeError::InvalidSyntax(
                    "st_ref_pic_set: delta_poc_s1_minus1 out of range",
                ));
            }
            prev += (delta_poc_s1_minus1 + 1) as i32;
            delta_poc_s1.push(prev);
            used_by_curr_pic_s1_flag.push(r.read_bit()? == 1);
        }
        Ok(ShortTermRps {
            num_negative_pics,
            num_positive_pics,
            delta_poc_s0,
            delta_poc_s1,
            used_by_curr_pic_s0_flag,
            used_by_curr_pic_s1_flag,
        })
    }
}
#[derive(Debug, Clone)]
pub struct Sps {
    pub sps_seq_parameter_set_id: u32,
    pub chroma_format_idc: u32,
    pub separate_colour_plane_flag: bool,
    pub pic_width_in_luma_samples: u32,
    pub pic_height_in_luma_samples: u32,
    pub conf_win_left_offset: u32,
    pub conf_win_right_offset: u32,
    pub conf_win_top_offset: u32,
    pub conf_win_bottom_offset: u32,
    pub bit_depth_luma: u8,
    pub bit_depth_chroma: u8,
    pub log2_max_pic_order_cnt_lsb: u8,
    pub min_cb_log2_size_y: u8,
    pub ctb_log2_size_y: u8,
    pub ctb_size_y: u32,
    pub min_tb_log2_size_y: u8,
    pub max_tb_log2_size_y: u8,
    pub max_transform_hierarchy_depth_inter: u32,
    pub max_transform_hierarchy_depth_intra: u32,
    pub scaling_list_enabled_flag: bool,
    pub scaling_list: Option<ScalingList>,
    pub amp_enabled_flag: bool,
    pub sample_adaptive_offset_enabled_flag: bool,
    pub pcm_enabled_flag: bool,
    pub pcm_sample_bit_depth_luma: u8,
    pub pcm_sample_bit_depth_chroma: u8,
    pub log2_min_pcm_cb_size: u8,
    pub log2_max_pcm_cb_size: u8,
    pub pcm_loop_filter_disabled_flag: bool,
    pub num_short_term_ref_pic_sets: u32,
    pub st_ref_pic_sets: Vec<ShortTermRps>,
    pub long_term_ref_pics_present_flag: bool,
    pub num_long_term_ref_pics_sps: u32,
    pub lt_ref_pic_poc_lsb_sps: Vec<u32>,
    pub used_by_curr_pic_lt_sps_flag: Vec<bool>,
    pub sps_temporal_mvp_enabled_flag: bool,
    pub strong_intra_smoothing_enabled_flag: bool,
    pub sps_max_dec_pic_buffering_minus1: u32,
    pub sps_max_num_reorder_pics: u32,
    pub sps_max_latency_increase_plus1: u32,
    pub range: SpsRangeExtension,
}
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct SpsRangeExtension {
    pub transform_skip_rotation_enabled_flag: bool,
    pub transform_skip_context_enabled_flag: bool,
    pub implicit_rdpcm_enabled_flag: bool,
    pub explicit_rdpcm_enabled_flag: bool,
    pub extended_precision_processing_flag: bool,
    pub intra_smoothing_disabled_flag: bool,
    pub high_precision_offsets_enabled_flag: bool,
    pub persistent_rice_adaptation_enabled_flag: bool,
    pub cabac_bypass_alignment_enabled_flag: bool,
}
impl Sps {
    pub fn needs_u16_samples(&self) -> bool {
        self.bit_depth_luma.max(self.bit_depth_chroma) > 8
    }
    pub fn chroma_array_type(&self) -> u32 {
        if self.separate_colour_plane_flag {
            0
        } else {
            self.chroma_format_idc
        }
    }
    pub fn sub_width_c(&self) -> u32 {
        match self.chroma_array_type() {
            1 | 2 => 2,
            _ => 1,
        }
    }
    pub fn sub_height_c(&self) -> u32 {
        match self.chroma_array_type() {
            1 => 2,
            _ => 1,
        }
    }
    pub fn pic_width_in_ctbs_y(&self) -> u32 {
        self.pic_width_in_luma_samples.div_ceil(self.ctb_size_y)
    }
    pub fn pic_height_in_ctbs_y(&self) -> u32 {
        self.pic_height_in_luma_samples.div_ceil(self.ctb_size_y)
    }
    pub fn cropped_width(&self) -> u32 {
        let sub_width_c: u32 = if self.chroma_format_idc == 1 { 2 } else { 1 };
        let crop = sub_width_c.saturating_mul(
            self.conf_win_left_offset
                .saturating_add(self.conf_win_right_offset),
        );
        self.pic_width_in_luma_samples.saturating_sub(crop)
    }
    pub fn cropped_height(&self) -> u32 {
        let sub_height_c: u32 = if self.chroma_format_idc == 1 { 2 } else { 1 };
        let crop = sub_height_c.saturating_mul(
            self.conf_win_top_offset
                .saturating_add(self.conf_win_bottom_offset),
        );
        self.pic_height_in_luma_samples.saturating_sub(crop)
    }
}
fn validate_conformance_window(
    width: u32,
    height: u32,
    sub_width_c: u32,
    sub_height_c: u32,
    left: u32,
    right: u32,
    top: u32,
    bottom: u32,
) -> Result<(), DecodeError> {
    let cropped_x = left
        .checked_add(right)
        .and_then(|value| value.checked_mul(sub_width_c))
        .ok_or(DecodeError::InvalidSyntax(
            "conformance window width overflow",
        ))?;
    let cropped_y = top
        .checked_add(bottom)
        .and_then(|value| value.checked_mul(sub_height_c))
        .ok_or(DecodeError::InvalidSyntax(
            "conformance window height overflow",
        ))?;
    if cropped_x >= width || cropped_y >= height {
        return Err(DecodeError::InvalidSyntax(
            "conformance window exceeds picture dimensions",
        ));
    }
    Ok(())
}
fn validate_transform_block_sizes(
    min_cb_log2: u8,
    ctb_log2: u8,
    min_tb_log2: u8,
    max_tb_log2: u8,
) -> Result<(), DecodeError> {
    if min_tb_log2 >= min_cb_log2 {
        return Err(DecodeError::InvalidSyntax(
            "MinTbLog2SizeY must be less than MinCbLog2SizeY",
        ));
    }
    if max_tb_log2 > ctb_log2.min(5) {
        return Err(DecodeError::InvalidSyntax(
            "MaxTbLog2SizeY exceeds Min(CtbLog2SizeY, 5)",
        ));
    }
    Ok(())
}
fn validate_transform_hierarchy_depths(
    ctb_log2: u8,
    min_tb_log2: u8,
    depth_inter: u32,
    depth_intra: u32,
) -> Result<(), DecodeError> {
    let max_depth = u32::from(ctb_log2.saturating_sub(min_tb_log2));
    if depth_inter > max_depth || depth_intra > max_depth {
        return Err(DecodeError::InvalidSyntax(
            "max_transform_hierarchy_depth out of range",
        ));
    }
    Ok(())
}
pub fn peek_sps_id(rbsp: &[u8]) -> Option<u32> {
    let mut r = BitstreamReader::new(rbsp);
    r.read_bits(4).ok()?;
    let max_sub_layers_minus1 = r.read_bits(3).ok()? as u8;
    if max_sub_layers_minus1 > 6 {
        return None;
    }
    r.read_bit().ok()?;
    parse_profile_tier_level(&mut r, max_sub_layers_minus1).ok()?;
    r.read_ue().ok()
}
fn parse_vui_and_extensions(
    r: &mut BitstreamReader,
    max_sub_layers_minus1: u8,
) -> Result<SpsRangeExtension, DecodeError> {
    if r.read_bit()? == 1 {
        skip_vui(r, max_sub_layers_minus1)?;
    }
    let mut ext = SpsRangeExtension::default();
    if r.read_bit()? == 0 {
        return Ok(ext); // sps_extension_present_flag
    }
    let range = r.read_bit()? == 1;
    let _multilayer = r.read_bit()?;
    let _3d = r.read_bit()?;
    let scc = r.read_bit()? == 1;
    let _extension_4bits = r.read_bits(4)?;
    if range {
        let mut flag = || -> Result<bool, DecodeError> { Ok(r.read_bit()? == 1) };
        ext.transform_skip_rotation_enabled_flag = flag()?;
        ext.transform_skip_context_enabled_flag = flag()?;
        ext.implicit_rdpcm_enabled_flag = flag()?;
        ext.explicit_rdpcm_enabled_flag = flag()?;
        ext.extended_precision_processing_flag = flag()?;
        ext.intra_smoothing_disabled_flag = flag()?;
        ext.high_precision_offsets_enabled_flag = flag()?;
        ext.persistent_rice_adaptation_enabled_flag = flag()?;
        ext.cabac_bypass_alignment_enabled_flag = flag()?;
    }
    if scc {
        return Err(DecodeError::Unsupported("screen content coding extension"));
    }
    Ok(ext)
}
fn skip_vui(r: &mut BitstreamReader, max_sub_layers_minus1: u8) -> Result<(), DecodeError> {
    if r.read_bit()? == 1 {
        if r.read_bits(8)? == 255 {
            r.read_bits(16)?;
            r.read_bits(16)?;
        }
    }
    if r.read_bit()? == 1 {
        r.read_bit()?; // overscan_appropriate_flag
    }
    if r.read_bit()? == 1 {
        r.read_bits(4)?;
        if r.read_bit()? == 1 {
            r.read_bits(24)?;
        }
    }
    if r.read_bit()? == 1 {
        r.read_ue()?; // chroma_sample_loc_type_top_field
        r.read_ue()?; // chroma_sample_loc_type_bottom_field
    }
    r.read_bits(3)?;
    if r.read_bit()? == 1 {
        for _ in 0..4 {
            r.read_ue()?; // default display window offsets
        }
    }
    if r.read_bit()? == 1 {
        r.read_bits(32)?;
        r.read_bits(32)?;
        if r.read_bit()? == 1 {
            r.read_ue()?; // vui_num_ticks_poc_diff_one_minus1
        }
        if r.read_bit()? == 1 {
            skip_hrd_parameters(r, true, max_sub_layers_minus1)?;
        }
    }
    if r.read_bit()? == 1 {
        r.read_bits(3)?;
        for _ in 0..5 {
            r.read_ue()?;
        }
    }
    Ok(())
}
fn skip_hrd_parameters(
    r: &mut BitstreamReader,
    common_inf_present: bool,
    max_sub_layers_minus1: u8,
) -> Result<(), DecodeError> {
    let (mut nal_hrd, mut vcl_hrd, mut sub_pic) = (false, false, false);
    if common_inf_present {
        nal_hrd = r.read_bit()? == 1;
        vcl_hrd = r.read_bit()? == 1;
        if nal_hrd || vcl_hrd {
            sub_pic = r.read_bit()? == 1;
            if sub_pic {
                r.read_bits(19)?;
            }
            r.read_bits(8)?; // bit_rate_scale, cpb_size_scale
            if sub_pic {
                r.read_bits(4)?; // cpb_size_du_scale
            }
            r.read_bits(15)?;
        }
    }
    for _ in 0..=max_sub_layers_minus1 {
        let fixed_general = r.read_bit()? == 1;
        let fixed_within_cvs = fixed_general || r.read_bit()? == 1;
        let mut low_delay = false;
        if fixed_within_cvs {
            r.read_ue()?; // elemental_duration_in_tc_minus1
        } else {
            low_delay = r.read_bit()? == 1;
        }
        let cpb_cnt = if low_delay { 1 } else { r.read_ue()? + 1 };
        if cpb_cnt > 32 {
            return Err(DecodeError::InvalidSyntax("cpb_cnt_minus1 out of range"));
        }
        for present in [nal_hrd, vcl_hrd] {
            if !present {
                continue;
            }
            for _ in 0..cpb_cnt {
                r.read_ue()?; // bit_rate_value_minus1
                r.read_ue()?; // cpb_size_value_minus1
                if sub_pic {
                    r.read_ue()?; // cpb_size_du_value_minus1
                    r.read_ue()?; // bit_rate_du_value_minus1
                }
                r.read_bit()?; // cbr_flag
            }
        }
    }
    Ok(())
}
pub fn parse_sps(rbsp: &[u8]) -> Result<Sps, DecodeError> {
    let mut r = BitstreamReader::new(rbsp);
    r.read_bits(4)?;
    let sps_max_sub_layers_minus1 = r.read_bits(3)? as u8;
    if sps_max_sub_layers_minus1 > 6 {
        return Err(DecodeError::InvalidSyntax(
            "sps_max_sub_layers_minus1 out of range",
        ));
    }
    r.read_bit()?;
    let ptl = parse_profile_tier_level(&mut r, sps_max_sub_layers_minus1)?;
    let sps_seq_parameter_set_id = r.read_ue()?;
    let chroma_format_idc = r.read_ue()?;
    if chroma_format_idc > 3 {
        return Err(DecodeError::InvalidSyntax("chroma_format_idc out of range"));
    }
    let mut separate_colour_plane_flag = false;
    if chroma_format_idc == 3 {
        separate_colour_plane_flag = r.read_bit()? == 1;
    }
    let chroma_array_type = if separate_colour_plane_flag {
        0
    } else {
        chroma_format_idc
    };
    if chroma_array_type != 1 && chroma_array_type != 3 {
        return Err(DecodeError::Unsupported(
            "only 4:2:0 and 4:4:4 chroma formats supported",
        ));
    }
    let pic_width_in_luma_samples = r.read_ue()?;
    let pic_height_in_luma_samples = r.read_ue()?;
    if pic_width_in_luma_samples == 0
        || pic_height_in_luma_samples == 0
        || pic_width_in_luma_samples > 16384
        || pic_height_in_luma_samples > 16384
    {
        return Err(DecodeError::InvalidSyntax(
            "pic_width/height_in_luma_samples out of range (0 or >16384)",
        ));
    }
    let conformance_window_flag = r.read_bit()? == 1;
    let mut conf_win_left_offset = 0u32;
    let mut conf_win_right_offset = 0u32;
    let mut conf_win_top_offset = 0u32;
    let mut conf_win_bottom_offset = 0u32;
    if conformance_window_flag {
        conf_win_left_offset = r.read_ue()?;
        conf_win_right_offset = r.read_ue()?;
        conf_win_top_offset = r.read_ue()?;
        conf_win_bottom_offset = r.read_ue()?;
        let (sub_w, sub_h) = if chroma_array_type == 1 {
            (2, 2)
        } else {
            (1, 1)
        };
        validate_conformance_window(
            pic_width_in_luma_samples,
            pic_height_in_luma_samples,
            sub_w,
            sub_h,
            conf_win_left_offset,
            conf_win_right_offset,
            conf_win_top_offset,
            conf_win_bottom_offset,
        )?;
    }
    let bit_depth_luma_minus8 = r.read_ue()?;
    let bit_depth_chroma_minus8 = r.read_ue()?;
    if bit_depth_luma_minus8 > 4 || bit_depth_chroma_minus8 > 4 {
        return Err(DecodeError::Unsupported("bit depth > 12"));
    }
    let bit_depth_luma = 8 + bit_depth_luma_minus8 as u8;
    let bit_depth_chroma = 8 + bit_depth_chroma_minus8 as u8;
    let log2_max_pic_order_cnt_lsb_minus4 = r.read_ue()?;
    if log2_max_pic_order_cnt_lsb_minus4 > 12 {
        return Err(DecodeError::InvalidSyntax(
            "log2_max_pic_order_cnt_lsb_minus4 out of range",
        ));
    }
    let log2_max_pic_order_cnt_lsb = (log2_max_pic_order_cnt_lsb_minus4 + 4) as u8;
    let sps_sub_layer_ordering_info_present_flag = r.read_bit()? == 1;
    let i_start = if sps_sub_layer_ordering_info_present_flag {
        0
    } else {
        sps_max_sub_layers_minus1 as usize
    };
    let mut sps_max_dec_pic_buffering_minus1: u32 = 0;
    let mut sps_max_num_reorder_pics: u32 = 0;
    let mut sps_max_latency_increase_plus1: u32 = 0;
    for _ in i_start..=sps_max_sub_layers_minus1 as usize {
        sps_max_dec_pic_buffering_minus1 = r.read_ue()?;
        sps_max_num_reorder_pics = r.read_ue()?;
        sps_max_latency_increase_plus1 = r.read_ue()?;
    }
    const MAX_DPB_SIZE: u32 = 16;
    if sps_max_dec_pic_buffering_minus1 >= MAX_DPB_SIZE || sps_max_num_reorder_pics >= MAX_DPB_SIZE
    {
        return Err(DecodeError::InvalidSyntax(
            "sps_max_dec_pic_buffering / num_reorder_pics out of range",
        ));
    }
    sps_max_dec_pic_buffering_minus1 =
        sps_max_dec_pic_buffering_minus1.max(sps_max_num_reorder_pics);
    let log2_min_luma_coding_block_size_minus3 = r.read_ue()?;
    let log2_diff_max_min_luma_coding_block_size = r.read_ue()?;
    if log2_min_luma_coding_block_size_minus3 > 3 || log2_diff_max_min_luma_coding_block_size > 3 {
        return Err(DecodeError::InvalidSyntax(
            "log2_min_luma_coding_block_size or diff out of range",
        ));
    }
    let min_cb_log2_size_y = (log2_min_luma_coding_block_size_minus3 + 3) as u8;
    let ctb_log2_size_y = min_cb_log2_size_y + log2_diff_max_min_luma_coding_block_size as u8;
    if !(4..=6).contains(&ctb_log2_size_y) {
        return Err(DecodeError::InvalidSyntax("CtbLog2SizeY out of range"));
    }
    let ctb_size_y: u32 = 1 << ctb_log2_size_y;
    let min_cb_mask = (1u32 << min_cb_log2_size_y) - 1;
    if pic_width_in_luma_samples & min_cb_mask != 0 || pic_height_in_luma_samples & min_cb_mask != 0
    {
        return Err(DecodeError::InvalidSyntax(
            "pic_width/height_in_luma_samples not a multiple of MinCbSizeY",
        ));
    }
    let log2_min_luma_transform_block_size_minus2 = r.read_ue()?;
    let log2_diff_max_min_luma_transform_block_size = r.read_ue()?;
    if log2_min_luma_transform_block_size_minus2 > 3
        || log2_diff_max_min_luma_transform_block_size > 3
    {
        return Err(DecodeError::InvalidSyntax(
            "log2 transform block size params out of range",
        ));
    }
    let min_tb_log2_size_y = (log2_min_luma_transform_block_size_minus2 + 2) as u8;
    let max_tb_log2_size_y = min_tb_log2_size_y + log2_diff_max_min_luma_transform_block_size as u8;
    validate_transform_block_sizes(
        min_cb_log2_size_y,
        ctb_log2_size_y,
        min_tb_log2_size_y,
        max_tb_log2_size_y,
    )?;
    let max_transform_hierarchy_depth_inter = r.read_ue()?;
    let max_transform_hierarchy_depth_intra = r.read_ue()?;
    validate_transform_hierarchy_depths(
        ctb_log2_size_y,
        min_tb_log2_size_y,
        max_transform_hierarchy_depth_inter,
        max_transform_hierarchy_depth_intra,
    )?;
    let scaling_list_enabled_flag = r.read_bit()? == 1;
    let scaling_list = if scaling_list_enabled_flag {
        let mut sl = ScalingList::default_scaling_list();
        let sps_scaling_list_data_present_flag = r.read_bit()? == 1;
        if sps_scaling_list_data_present_flag {
            parse_scaling_list_data(&mut r, &mut sl)?;
        }
        Some(sl)
    } else {
        None
    };
    let amp_enabled_flag = r.read_bit()? == 1;
    let sample_adaptive_offset_enabled_flag = r.read_bit()? == 1;
    let pcm_enabled_flag = r.read_bit()? == 1;
    let (
        pcm_sample_bit_depth_luma,
        pcm_sample_bit_depth_chroma,
        log2_min_pcm_cb_size,
        log2_max_pcm_cb_size,
        pcm_loop_filter_disabled_flag,
    ) = if pcm_enabled_flag {
        let pcm_bd_luma = (r.read_bits(4)? + 1) as u8;
        let pcm_bd_chroma = (r.read_bits(4)? + 1) as u8;
        if pcm_bd_luma > bit_depth_luma || pcm_bd_chroma > bit_depth_chroma {
            return Err(DecodeError::InvalidSyntax(
                "pcm_sample_bit_depth exceeds bit depth",
            ));
        }
        let log2_min_pcm_cb_size_minus3 = r.read_ue()?;
        let log2_diff_max_min_pcm = r.read_ue()?;
        if log2_min_pcm_cb_size_minus3 > 2 || log2_diff_max_min_pcm > 2 {
            return Err(DecodeError::InvalidSyntax(
                "pcm log2 coding block size params out of range",
            ));
        }
        let log2_min_pcm_cb_size = (log2_min_pcm_cb_size_minus3 + 3) as u8;
        let log2_max_pcm_cb_size = log2_min_pcm_cb_size + log2_diff_max_min_pcm as u8;
        let pcm_loop_filter_disabled = r.read_bit()? == 1;
        (
            pcm_bd_luma,
            pcm_bd_chroma,
            log2_min_pcm_cb_size,
            log2_max_pcm_cb_size,
            pcm_loop_filter_disabled,
        )
    } else {
        (bit_depth_luma, bit_depth_chroma, 8u8, 0u8, false)
    };
    let num_short_term_ref_pic_sets = r.read_ue()?;
    if num_short_term_ref_pic_sets as usize > MAX_SHORT_TERM_REF_PIC_SETS {
        return Err(DecodeError::InvalidSyntax(
            "num_short_term_ref_pic_sets out of range",
        ));
    }
    let mut st_ref_pic_sets: Vec<ShortTermRps> =
        Vec::with_capacity(num_short_term_ref_pic_sets as usize);
    for i in 0..num_short_term_ref_pic_sets as usize {
        let rps = parse_st_ref_pic_set(
            &mut r,
            i,
            num_short_term_ref_pic_sets as usize,
            &st_ref_pic_sets,
        )?;
        if rps.num_delta_pocs() > sps_max_dec_pic_buffering_minus1 as usize {
            return Err(DecodeError::InvalidSyntax(
                "st_ref_pic_set larger than the DPB",
            ));
        }
        st_ref_pic_sets.push(rps);
    }
    let long_term_ref_pics_present_flag = r.read_bit()? == 1;
    let mut num_long_term_ref_pics_sps: u32 = 0;
    let mut lt_ref_pic_poc_lsb_sps: Vec<u32> = Vec::new();
    let mut used_by_curr_pic_lt_sps_flag: Vec<bool> = Vec::new();
    if long_term_ref_pics_present_flag {
        num_long_term_ref_pics_sps = r.read_ue()?;
        if num_long_term_ref_pics_sps as usize > MAX_LONG_TERM_REF_PICS_SPS {
            return Err(DecodeError::InvalidSyntax(
                "num_long_term_ref_pics_sps out of range",
            ));
        }
        lt_ref_pic_poc_lsb_sps.reserve(num_long_term_ref_pics_sps as usize);
        used_by_curr_pic_lt_sps_flag.reserve(num_long_term_ref_pics_sps as usize);
        for _ in 0..num_long_term_ref_pics_sps {
            lt_ref_pic_poc_lsb_sps.push(r.read_bits(log2_max_pic_order_cnt_lsb)?);
            used_by_curr_pic_lt_sps_flag.push(r.read_bit()? == 1);
        }
    }
    let sps_temporal_mvp_enabled_flag = r.read_bit()? == 1;
    let strong_intra_smoothing_enabled_flag = r.read_bit()? == 1;
    let range = match parse_vui_and_extensions(&mut r, sps_max_sub_layers_minus1) {
        Ok(range) => range,
        Err(_) if ptl.general_profile_idc <= 3 => SpsRangeExtension::default(),
        Err(e @ DecodeError::Unsupported(_)) => return Err(e),
        Err(_) => {
            return Err(DecodeError::Unsupported(
                "SPS VUI / extension data could not be parsed",
            ));
        }
    };
    Ok(Sps {
        sps_seq_parameter_set_id,
        chroma_format_idc,
        separate_colour_plane_flag,
        pic_width_in_luma_samples,
        pic_height_in_luma_samples,
        conf_win_left_offset,
        conf_win_right_offset,
        conf_win_top_offset,
        conf_win_bottom_offset,
        bit_depth_luma,
        bit_depth_chroma,
        log2_max_pic_order_cnt_lsb,
        min_cb_log2_size_y,
        ctb_log2_size_y,
        ctb_size_y,
        min_tb_log2_size_y,
        max_tb_log2_size_y,
        max_transform_hierarchy_depth_inter,
        max_transform_hierarchy_depth_intra,
        scaling_list_enabled_flag,
        scaling_list,
        amp_enabled_flag,
        sample_adaptive_offset_enabled_flag,
        pcm_enabled_flag,
        pcm_sample_bit_depth_luma,
        pcm_sample_bit_depth_chroma,
        log2_min_pcm_cb_size,
        log2_max_pcm_cb_size,
        pcm_loop_filter_disabled_flag,
        num_short_term_ref_pic_sets,
        st_ref_pic_sets,
        long_term_ref_pics_present_flag,
        num_long_term_ref_pics_sps,
        lt_ref_pic_poc_lsb_sps,
        used_by_curr_pic_lt_sps_flag,
        sps_temporal_mvp_enabled_flag,
        strong_intra_smoothing_enabled_flag,
        sps_max_dec_pic_buffering_minus1,
        sps_max_num_reorder_pics,
        sps_max_latency_increase_plus1,
        range,
    })
}
