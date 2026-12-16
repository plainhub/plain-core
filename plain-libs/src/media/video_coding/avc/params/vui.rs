// Adapted from h264r-common 0.2.0 for in-process video conversion (see SOURCE.json).
use crate::media::video_coding::avc::bits::BitWriter;

use crate::media::video_coding::avc::frame::ColorFacts;
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Vui {
    pub sar: Option<(u16, u16)>,
    pub video_signal_type_present: bool,
    pub video_format: u8,
    pub video_full_range_flag: bool,
    pub colour_description_present: bool,
    pub colour_primaries: u8,
    pub transfer_characteristics: u8,
    pub matrix_coefficients: u8,
    pub chroma_loc: Option<(u32, u32)>,
    pub timing_info: Option<(u32, u32, bool)>,
    pub bitstream_restriction: Option<(u32, u32)>,
}
impl Vui {
    #[must_use]
    pub fn from_color_and_timing(
        color: ColorFacts,
        timing: Option<(u32, u32, bool)>,
        bitstream_restriction: Option<(u32, u32)>,
    ) -> Self {
        let chroma_loc = color.chroma_location.to_vui().map(|c| (c, c));
        Self {
            sar: Some((1, 1)),
            video_signal_type_present: true,
            video_format: 5,
            video_full_range_flag: color.full_range,
            colour_description_present: true,
            colour_primaries: color.primaries,
            transfer_characteristics: color.transfer,
            matrix_coefficients: color.matrix,
            chroma_loc,
            timing_info: timing,
            bitstream_restriction,
        }
    }
    pub fn write(&self, w: &mut BitWriter) {
        if let Some((sw, sh)) = self.sar {
            w.write_bit(true);
            if sw == 1 && sh == 1 {
                w.write_bits(1, 8);
            } else {
                w.write_bits(255, 8);
                w.write_bits(u32::from(sw), 16);
                w.write_bits(u32::from(sh), 16);
            }
        } else {
            w.write_bit(false);
        }
        w.write_bit(false); // overscan_info_present_flag
        if self.video_signal_type_present {
            w.write_bit(true);
            w.write_bits(u32::from(self.video_format & 0x07), 3);
            w.write_bit(self.video_full_range_flag);
            if self.colour_description_present {
                w.write_bit(true);
                w.write_bits(u32::from(self.colour_primaries), 8);
                w.write_bits(u32::from(self.transfer_characteristics), 8);
                w.write_bits(u32::from(self.matrix_coefficients), 8);
            } else {
                w.write_bit(false);
            }
        } else {
            w.write_bit(false);
        }
        if let Some((top, bot)) = self.chroma_loc {
            w.write_bit(true);
            w.write_ue(top);
            w.write_ue(bot);
        } else {
            w.write_bit(false);
        }
        if let Some((num_units, time_scale, fixed)) = self.timing_info {
            w.write_bit(true);
            w.write_bits(num_units, 32);
            w.write_bits(time_scale, 32);
            w.write_bit(fixed);
        } else {
            w.write_bit(false);
        }
        w.write_bit(false); // nal_hrd_parameters_present_flag
        w.write_bit(false); // vcl_hrd_parameters_present_flag
        w.write_bit(false); // pic_struct_present_flag
        if let Some((max_reorder, max_buffering)) = self.bitstream_restriction {
            w.write_bit(true);
            w.write_bit(true); // motion_vectors_over_pic_boundaries_flag
            w.write_ue(0); // max_bytes_per_pic_denom
            w.write_ue(0); // max_bits_per_mb_denom
            w.write_ue(11); // log2_max_mv_length_horizontal
            w.write_ue(11); // log2_max_mv_length_vertical
            w.write_ue(max_reorder);
            w.write_ue(max_buffering);
        } else {
            w.write_bit(false);
        }
    }
}
