// Adapted from h264r-common 0.2.0 for in-process video conversion (see SOURCE.json).
use crate::media::video_coding::avc::error::{Error, Result};
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AvccConfig {
    pub profile_idc: u8,
    pub profile_compatibility: u8,
    pub level_idc: u8,
    pub length_size: u8,
    pub sps_nals: Vec<Vec<u8>>,
    pub pps_nals: Vec<Vec<u8>>,
}
impl AvccConfig {
    pub fn write(&self) -> Result<Vec<u8>> {
        if !(1..=4).contains(&self.length_size) {
            return Err(Error::InvalidValue {
                field: "length_size",
                value: i64::from(self.length_size),
                reason: "must be in 1..=4",
            });
        }
        if self.sps_nals.len() > 31 {
            return Err(Error::InvalidValue {
                field: "numOfSequenceParameterSets",
                value: self.sps_nals.len() as i64,
                reason: "must be at most 31",
            });
        }
        if self.pps_nals.len() > 255 {
            return Err(Error::InvalidValue {
                field: "numOfPictureParameterSets",
                value: self.pps_nals.len() as i64,
                reason: "must be at most 255",
            });
        }
        let mut out = Vec::with_capacity(32);
        out.push(1); // configurationVersion
        out.push(self.profile_idc);
        out.push(self.profile_compatibility);
        out.push(self.level_idc);
        out.push(0xFC | ((self.length_size - 1) & 0x03));
        out.push(0xE0 | (self.sps_nals.len() as u8 & 0x1F));
        for sps in &self.sps_nals {
            let len = u16::try_from(sps.len()).map_err(|_| Error::InvalidValue {
                field: "sps_length",
                value: sps.len() as i64,
                reason: "exceeds u16::MAX",
            })?;
            out.extend_from_slice(&len.to_be_bytes());
            out.extend_from_slice(sps);
        }
        out.push(self.pps_nals.len() as u8);
        for pps in &self.pps_nals {
            let len = u16::try_from(pps.len()).map_err(|_| Error::InvalidValue {
                field: "pps_length",
                value: pps.len() as i64,
                reason: "exceeds u16::MAX",
            })?;
            out.extend_from_slice(&len.to_be_bytes());
            out.extend_from_slice(pps);
        }
        if matches!(self.profile_idc, 100 | 110 | 122 | 144) {
            out.push(0xFC | 1); // chroma_format = 1 (4:2:0)
            out.push(0xF8); // bit_depth_luma_minus8 = 0
            out.push(0xF8); // bit_depth_chroma_minus8 = 0
            out.push(0); // numOfSequenceParameterSetExt = 0
        }
        Ok(out)
    }
}
