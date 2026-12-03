use plain_graphql::{Enum, ID, SimpleObject};

use plain_rs::infrastructure::types::Instant;
use plain_rs::infrastructure::types::Long;

#[derive(Enum, Copy, Clone, Eq, PartialEq, Debug, Default, serde::Serialize, serde::Deserialize)]
pub enum DriveType {
    #[default]
    InternalStorage,
    Sdcard,
    UsbStorage,
    App,
}

impl DriveType {
    pub(crate) fn parse(value: &str) -> Self {
        match value {
            "SDCARD" => Self::Sdcard,
            "USB_STORAGE" => Self::UsbStorage,
            "APP" => Self::App,
            _ => Self::InternalStorage,
        }
    }
}

#[derive(SimpleObject, Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct Mount {
    pub id: ID,
    pub name: String,
    pub display_name: String,
    pub path: String,
    #[graphql(name = "mountPoint")]
    pub mount_point: String,
    #[graphql(name = "fsType")]
    pub fs_type: String,
    #[graphql(name = "totalBytes")]
    pub total_bytes: Long,
    #[graphql(name = "usedBytes")]
    pub used_bytes: Long,
    #[graphql(name = "freeBytes")]
    pub free_bytes: Long,
    pub remote: bool,
    pub alias: String,
    #[graphql(name = "driveType")]
    pub drive_type: DriveType,
    #[graphql(name = "diskId")]
    pub disk_id: String,
    pub label: String,
    pub disk_model: String,
}

#[derive(SimpleObject)]
pub struct VolumeBookmark {
    pub id: ID,
    pub path: String,
    pub bookmark: String,
}

impl From<plain_rs::infrastructure::db::VolumeBookmark> for VolumeBookmark {
    fn from(record: plain_rs::infrastructure::db::VolumeBookmark) -> Self {
        Self {
            id: ID(record.id),
            path: record.path,
            bookmark: plain_libs::utils::base64::base64_encode(&record.bookmark),
        }
    }
}

/// One entry of a directory listing or a search page.
#[derive(SimpleObject, Clone, Debug)]
#[graphql(complex)]
pub struct File {
    #[graphql(skip)]
    pub resource_url: Option<String>,
    pub permission: String,
    /// Empty for non-media files — exposed as `null` rather than an empty id.
    #[graphql(name = "mediaId")]
    pub file_id: Option<ID>,
    pub name: String,
    pub path: String,
    #[graphql(name = "createdAt")]
    pub created_at: Option<Instant>,
    #[graphql(name = "updatedAt")]
    pub updated_at: Instant,
    pub size: Long,
    #[graphql(name = "isDir")]
    pub is_dir: bool,
    #[graphql(name = "childCount")]
    pub child_count: i32,
}

impl From<plain_libs::filesystem::record::FileRecord> for File {
    fn from(record: plain_libs::filesystem::record::FileRecord) -> Self {
        Self {
            resource_url: None,
            permission: record.permission,
            file_id: (!record.file_id.is_empty()).then(|| record.file_id.into()),
            name: record.name,
            path: record.path,
            created_at: record
                .created_at
                .and_then(plain_libs::chrono::DateTime::from_timestamp_millis)
                .map(plain_rs::infrastructure::types::Instant),
            updated_at: plain_rs::infrastructure::types::Instant(
                plain_libs::chrono::DateTime::from_timestamp_millis(record.updated_at)
                    .unwrap_or_default(),
            ),
            size: Long(record.size),
            is_dir: record.is_dir,
            child_count: record.child_count,
        }
    }
}

#[plain_graphql::ComplexObject]
impl File {
    fn url(&self, ctx: &plain_graphql::Context<'_>) -> plain_graphql::Result<String> {
        if let Some(url) = &self.resource_url {
            return Ok(url.clone());
        }
        let (scope, token) = crate::graphql::executor::resource_credentials(ctx)?;
        let key = plain_libs::utils::base64::base64_decode_checked(&token)?;
        let resource = if let Some(id) = &self.file_id {
            plain_rs::features::files::resource_link::Resource {
                r#type: plain_rs::features::files::resource_link::ResourceType::Media,
                id: id.0.clone(),
            }
        } else {
            plain_rs::features::files::resource_link::Resource::reference(&self.path)
        };
        let id = plain_rs::features::files::resource_link::seal(&scope, &key, &resource)?;
        Ok(plain_rs::features::services::files::links::download_url(
            &id,
        ))
    }

    fn is_system(&self) -> plain_graphql::Result<bool> {
        plain_libs::filesystem::system_items::contains(&self.path)
            .map_err(plain_graphql::Error::new)
    }
}

#[derive(SimpleObject, Clone, Debug)]
pub struct Location {
    pub latitude: f64,
    pub longitude: f64,
}

#[derive(SimpleObject, Clone, Debug)]
pub struct ImageFileInfo {
    pub make: String,
    pub model: String,
    pub rotation: i32,
    pub color_space: String,
    pub aperture_value: f64,
    pub exposure_time: String,
    pub focal_length: String,
    pub iso_speed: i32,
    pub taken_at: Option<plain_rs::infrastructure::types::Instant>,
    pub flash: i32,
    pub f_number: f64,
    pub exposure_program: i32,
    pub metering_mode: i32,
    pub white_balance: i32,
    pub creator: String,
    pub resolution_x: i32,
    pub resolution_y: i32,
    pub description: String,

    pub width: i32,
    pub height: i32,
    pub location: Option<Location>,
}

#[derive(SimpleObject, Clone, Debug)]
pub struct AudioFileInfo {
    #[graphql(name = "durationMs")]
    pub duration_ms: Long,
    pub location: Option<Location>,
}

#[derive(SimpleObject, Clone, Debug)]
pub struct VideoFileInfo {
    pub width: i32,
    pub height: i32,
    #[graphql(name = "durationMs")]
    pub duration_ms: Long,
    pub rotation: i32,
    pub display_width: i32,
    pub display_height: i32,
    pub bitrate: Long,
    pub frame_rate: f64,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub genre: String,
    pub taken_at: Option<Instant>,
    pub writer: String,
    pub composer: String,
    pub location: Option<Location>,
}

#[derive(plain_graphql::Union, Clone, Debug)]
pub enum MediaFileInfo {
    Image(ImageFileInfo),
    Audio(AudioFileInfo),
    Video(VideoFileInfo),
}

/// Stat plus the media probe for one path. `data` is `null` when the name
/// is not a media extension, which is why it is a union and not a
/// single struct.
#[derive(SimpleObject, Clone, Debug)]
pub struct FileInfo {
    pub path: String,
    #[graphql(name = "updatedAt")]
    pub updated_at: Instant,
    pub size: Long,
    pub data: Option<MediaFileInfo>,
}
