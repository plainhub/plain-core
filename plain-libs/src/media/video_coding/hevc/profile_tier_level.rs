// Adapted from rust_h265 0.4.1 for in-process video conversion (see SOURCE.json).
use crate::media::video_coding::hevc::bitstream::BitstreamReader;
use crate::media::video_coding::hevc::error::DecodeError;
#[derive(Debug, Clone, Copy)]
pub struct ProfileTierLevel {
    pub general_profile_idc: u8,
}
pub fn parse_profile_tier_level(
    reader: &mut BitstreamReader,
    max_sub_layers_minus1: u8,
) -> Result<ProfileTierLevel, DecodeError> {
    reader.read_bits(2)?;
    reader.read_bit()?;
    let general_profile_idc = reader.read_bits(5)? as u8;
    let _ = reader.read_bits(32)?;
    let _general_progressive_source_flag = reader.read_bit()?;
    let _general_interlaced_source_flag = reader.read_bit()?;
    let _general_non_packed_constraint_flag = reader.read_bit()?;
    let _general_frame_only_constraint_flag = reader.read_bit()?;
    let _ = reader.read_bits(22)?;
    let _ = reader.read_bits(22)?;
    reader.read_bits(8)?;
    if max_sub_layers_minus1 > 0 {
        let mut sub_layer_profile_present = [false; 7];
        let mut sub_layer_level_present = [false; 7];
        for i in 0..max_sub_layers_minus1 as usize {
            sub_layer_profile_present[i] = reader.read_bit()? == 1;
            sub_layer_level_present[i] = reader.read_bit()? == 1;
        }
        for _ in (max_sub_layers_minus1 as usize)..8 {
            let _ = reader.read_bits(2)?;
        }
        for i in 0..max_sub_layers_minus1 as usize {
            if sub_layer_profile_present[i] {
                let _ = reader.read_bits(2)?; // sub_layer_profile_space
                let _ = reader.read_bit()?; // sub_layer_tier_flag
                let _ = reader.read_bits(5)?; // sub_layer_profile_idc
                let _ = reader.read_bits(32)?; // sub_layer_profile_compatibility_flag[32]
                let _ = reader.read_bits(4)?; // four source/constraint flags
                let _ = reader.read_bits(22)?; // 22 + 22 of constraint/reserved
                let _ = reader.read_bits(22)?;
            }
            if sub_layer_level_present[i] {
                let _ = reader.read_bits(8)?; // sub_layer_level_idc
            }
        }
    }
    Ok(ProfileTierLevel {
        general_profile_idc,
    })
}
