use crate::features::capability::Capability;
#[derive(
    serde::Serialize, serde::Deserialize, Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Debug,
)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
#[cfg_attr(feature = "graphql", derive(plain_graphql::Enum))]
pub enum AccessFeature {
    Images,
    Videos,
    Audio,
    Docs,
    Files,
    Contacts,
    Sms,
    Calls,
    CallPhone,
    PhoneNumber,
    Apps,
    Notifications,
    Clipboard,
    Adb,
    HardwareSpeaker,
    HardwareMicrophone,
    HardwareCamera,
}
impl AccessFeature {
    pub const FILE_FEATURES: [Self; 5] = [
        Self::Images,
        Self::Videos,
        Self::Audio,
        Self::Docs,
        Self::Files,
    ];
    pub const ALL: [Self; 17] = [
        Self::Images,
        Self::Videos,
        Self::Audio,
        Self::Docs,
        Self::Files,
        Self::Contacts,
        Self::Sms,
        Self::Calls,
        Self::CallPhone,
        Self::PhoneNumber,
        Self::Apps,
        Self::Notifications,
        Self::Clipboard,
        Self::Adb,
        Self::HardwareSpeaker,
        Self::HardwareMicrophone,
        Self::HardwareCamera,
    ];
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Images => "IMAGES",
            Self::Videos => "VIDEOS",
            Self::Audio => "AUDIO",
            Self::Docs => "DOCS",
            Self::Files => "FILES",
            Self::Contacts => "CONTACTS",
            Self::Sms => "SMS",
            Self::Calls => "CALLS",
            Self::CallPhone => "CALL_PHONE",
            Self::PhoneNumber => "PHONE_NUMBER",
            Self::Apps => "APPS",
            Self::Notifications => "NOTIFICATIONS",
            Self::Clipboard => "CLIPBOARD",
            Self::Adb => "ADB",
            Self::HardwareSpeaker => "HARDWARE_SPEAKER",
            Self::HardwareMicrophone => "HARDWARE_MICROPHONE",
            Self::HardwareCamera => "HARDWARE_CAMERA",
        }
    }
    pub fn capability(self) -> Option<Capability> {
        Some(match self {
            Self::Contacts | Self::Sms | Self::Calls | Self::CallPhone | Self::PhoneNumber => {
                Capability::Telephony
            }
            Self::Apps => Capability::Packages,
            Self::Notifications => Capability::Notifications,
            Self::Clipboard => Capability::Clipboard,
            Self::Adb => Capability::Adb,
            Self::HardwareSpeaker => Capability::HardwareSpeaker,
            Self::HardwareMicrophone => Capability::HardwareMicrophone,
            Self::HardwareCamera => Capability::HardwareCamera,
            Self::Images | Self::Videos | Self::Audio | Self::Docs | Self::Files => return None,
        })
    }
    pub fn parse(value: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|feature| feature.as_str() == value)
    }
}

#[cfg(test)]
#[path = "../../../tests/plain-rs/unit/features/access.rs"]
mod tests;
