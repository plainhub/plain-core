use super::channel_mask::ChannelMask;
use std::time::Duration;

#[derive(Debug, PartialEq, Eq, Clone)]
#[non_exhaustive]
pub struct FileProperties {
    pub(crate) duration: Duration,
    pub(crate) overall_bitrate: Option<u32>,
    pub(crate) audio_bitrate: Option<u32>,
    pub(crate) sample_rate: Option<u32>,
    pub(crate) bit_depth: Option<u8>,
    pub(crate) channels: Option<u8>,
    pub(crate) channel_mask: Option<ChannelMask>,
}

impl Default for FileProperties {
    fn default() -> Self {
        Self {
            duration: Duration::ZERO,
            overall_bitrate: None,
            audio_bitrate: None,
            sample_rate: None,
            bit_depth: None,
            channels: None,
            channel_mask: None,
        }
    }
}

impl FileProperties {
    pub fn duration(&self) -> Duration {
        self.duration
    }
}
