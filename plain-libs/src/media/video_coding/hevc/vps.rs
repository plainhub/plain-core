// Adapted from rust_h265 0.4.1 for in-process video conversion (see SOURCE.json).
use crate::media::video_coding::hevc::bitstream::BitstreamReader;
use crate::media::video_coding::hevc::error::DecodeError;
use crate::media::video_coding::hevc::profile_tier_level::parse_profile_tier_level;
pub fn parse_vps(rbsp: &[u8]) -> Result<(), DecodeError> {
    let mut r = BitstreamReader::new(rbsp);
    r.read_bits(4)?;
    let _vps_base_layer_internal_flag = r.read_bit()?;
    let _vps_base_layer_available_flag = r.read_bit()?;
    r.read_bits(6)?;
    let vps_max_sub_layers_minus1 = r.read_bits(3)? as u8;
    if vps_max_sub_layers_minus1 > 6 {
        return Err(DecodeError::InvalidSyntax(
            "vps_max_sub_layers_minus1 out of range",
        ));
    }
    r.read_bit()?;
    let vps_reserved_0xffff_16bits = r.read_bits(16)?;
    if vps_reserved_0xffff_16bits != 0xFFFF {
        return Err(DecodeError::InvalidSyntax(
            "vps_reserved_0xffff_16bits != 0xFFFF",
        ));
    }
    parse_profile_tier_level(&mut r, vps_max_sub_layers_minus1)?;
    let vps_sub_layer_ordering_info_present_flag = r.read_bit()? == 1;

    let i_start = if vps_sub_layer_ordering_info_present_flag {
        0
    } else {
        vps_max_sub_layers_minus1 as usize
    };
    for _ in i_start..=vps_max_sub_layers_minus1 as usize {
        r.read_ue()?;
        r.read_ue()?;
        r.read_ue()?;
    }
    let vps_max_layer_id = r.read_bits(6)? as u8;
    let vps_num_layer_sets_minus1 = r.read_ue()?;
    if vps_num_layer_sets_minus1 > 1023 {
        return Err(DecodeError::InvalidSyntax("invalid layer set count"));
    }
    for _ in 1..=vps_num_layer_sets_minus1 {
        for _ in 0..=vps_max_layer_id {
            let _ = r.read_bit()?;
        }
    }
    let vps_timing_info_present_flag = r.read_bit()? == 1;
    if vps_timing_info_present_flag {
        let _vps_num_units_in_tick = r.read_bits(32)?;
        let _vps_time_scale = r.read_bits(32)?;
        let vps_poc_proportional_to_timing_flag = r.read_bit()? == 1;
        if vps_poc_proportional_to_timing_flag {
            let _vps_num_ticks_poc_diff_one_minus1 = r.read_ue()?;
        }
        let _vps_num_hrd_parameters = r.read_ue()?;
    }
    Ok(())
}
