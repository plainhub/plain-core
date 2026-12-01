use plain_graphql::{ID, SimpleObject};

use plain_rs::features::enums::MediaDataType;
use plain_rs::infrastructure::types::{Instant, Long};
use serde::Deserialize;

#[derive(SimpleObject, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ActionCompletion {
    pub confirmation_id: String,
    pub success: bool,
}
#[derive(SimpleObject, Deserialize)]
pub struct MirrorState {
    pub running: bool,
}
#[derive(SimpleObject, Deserialize)]
pub struct MediaChange {
    pub types: Vec<MediaDataType>,
}
#[derive(SimpleObject, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FeedSyncChange {
    pub feed_id: ID,
    pub error: Option<String>,
    pub canceled: Option<bool>,
}
#[derive(SimpleObject, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UploadMergeResult {
    pub file_id: ID,
    pub ok: bool,
    pub value: Option<String>,
    pub merged_size: Option<Long>,
    pub error: Option<String>,
}
#[derive(SimpleObject, Deserialize)]
pub struct SmsProviderChange {
    pub uris: Vec<String>,
}
#[derive(SimpleObject, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SmsSendResult {
    pub request_id: String,
    pub success: bool,
    pub result_code: Option<i32>,
}
#[derive(SimpleObject, Deserialize)]
#[graphql(complex)]
pub struct ClipboardChange {
    pub text: String,
    pub sensitive: bool,
    #[graphql(skip)]
    pub time: Long,
}

#[derive(SimpleObject, Deserialize, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MirrorCodecConfiguration {
    pub annex_b: String,
}

#[derive(SimpleObject, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChannelInvite {
    pub channel_id: ID,
    pub channel_name: String,
    pub owner_peer_id: ID,
    pub owner_peer_name: String,
}
#[derive(SimpleObject, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChannelInviteCancellation {
    pub channel_id: ID,
    pub owner_peer_id: ID,
}
#[derive(SimpleObject, Deserialize)]
pub struct ChannelChange {
    pub changed: bool,
    pub invite: Option<ChannelInvite>,
    pub cancel: Option<ChannelInviteCancellation>,
}
#[derive(SimpleObject, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImageModelsUpdate {
    pub version: Long,
    pub status: plain_rs::features::services::images::status::ImageSearchStatusType,
    pub download_progress: i32,
    pub error_message: String,
    pub model_size: Long,
    pub model_dir: String,
    pub is_indexing: bool,
    pub total_images: i32,
    pub indexed_images: i32,
}
#[derive(SimpleObject, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PairingRequestNotice {
    pub from_ip: String,
    pub from_id: ID,
    pub from_name: String,
    pub device_type: plain_rs::features::services::device::types::DeviceType,
    pub verification_code: String,
    pub identity_changed: bool,
}
#[derive(SimpleObject, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PairingCompletedNotice {
    pub device_id: ID,
    pub device_name: String,
    pub ip: String,
    pub port: Option<i32>,
    pub device_type: Option<plain_rs::features::services::device::types::DeviceType>,
    pub request_id: Option<String>,
}
#[derive(SimpleObject, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PairingProgressNotice {
    pub verification_code: Option<String>,
    pub device_id: ID,
    pub device_name: String,
    pub error: Option<plain_rs::features::services::discovery::pairing_error::PairingErrorCode>,
}
#[derive(SimpleObject, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PomodoroAction {
    pub today: plain_rs::features::services::pomodoro::PomodoroToday,
    pub completed_state: Option<plain_rs::features::services::pomodoro::PomodoroState>,
}

#[cfg(test)]
#[path = "../../../../tests/plain-server/unit/graphql/subscriptions/models.rs"]
mod tests;

#[plain_graphql::ComplexObject]
impl ClipboardChange {
    fn time(&self) -> plain_graphql::Result<Instant> {
        crate::graphql::types::instant_from_millis(self.time.0)
    }
}
