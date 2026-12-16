// Adapted from h264r-encoder 0.2.0 for in-process video conversion (see SOURCE.json).
use crate::media::video_coding::avc::error::{Error, Result};
#[derive(Debug)]
pub struct EncoderConfig {
    pub width: u32,
    pub height: u32,
    pub fps_num: u32,
    pub fps_den: u32,
}
impl EncoderConfig {
    pub fn validate(&self) -> Result<()> {
        if self.width == 0 || self.width > 16384 {
            return Err(Error::InvalidValue {
                field: "width",
                value: i64::from(self.width),
                reason: "must be in 1..=16384",
            });
        }
        if !self.width.is_multiple_of(2) {
            return Err(Error::InvalidValue {
                field: "width",
                value: i64::from(self.width),
                reason: "4:2:0 requires even width",
            });
        }
        if self.height == 0 || self.height > 16384 {
            return Err(Error::InvalidValue {
                field: "height",
                value: i64::from(self.height),
                reason: "must be in 1..=16384",
            });
        }
        if !self.height.is_multiple_of(2) {
            return Err(Error::InvalidValue {
                field: "height",
                value: i64::from(self.height),
                reason: "4:2:0 requires even height",
            });
        }
        if self.fps_num == 0 || self.fps_den == 0 {
            return Err(Error::InvalidValue {
                field: "fps",
                value: 0,
                reason: "fps_num and fps_den must be > 0",
            });
        }
        Ok(())
    }
    #[must_use]
    pub const fn level_idc(&self) -> u8 {
        let mbs = self
            .width
            .div_ceil(16)
            .saturating_mul(self.height.div_ceil(16));
        if mbs <= 396 {
            20
        } else if mbs <= 1620 {
            30
        } else if mbs <= 3600 {
            31
        } else if mbs <= 8192 {
            40
        } else if mbs <= 22080 {
            50
        } else {
            51
        }
    }
}
