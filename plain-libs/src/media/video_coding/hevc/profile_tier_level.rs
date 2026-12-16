// Adapted from rust_h265 0.4.1 for in-process video conversion (see SOURCE.json).
use crate::media::video_coding::hevc::bitstream::BitstreamReader;
use crate::media::video_coding::hevc::error::DecodeError;
fn profile_idc(reader: &mut BitstreamReader) -> Result<u8, DecodeError> {
    reader.read_bits(3)?;
    let idc = reader.read_bits(5)? as u8;
    reader.read_bits(32)?; // compatibility flags
    reader.read_bits(32)?; // source and constraint flags (48 bits)
    reader.read_bits(16)?;
    Ok(idc)
}
pub fn parse_profile_tier_level(
    reader: &mut BitstreamReader,
    max_sub_layers_minus1: u8,
) -> Result<u8, DecodeError> {
    let general_profile_idc = profile_idc(reader)?;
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
                profile_idc(reader)?;
            }
            if sub_layer_level_present[i] {
                let _ = reader.read_bits(8)?; // sub_layer_level_idc
            }
        }
    }
    Ok(general_profile_idc)
}
