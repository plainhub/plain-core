use crate::features::enums::DataType;
use crate::features::services::files::file_task_media::Identity;
use crate::features::services::files::links::File;
use plain_libs::chrono::{DateTime, Utc};
use plain_libs::serde_json::Value;
use serde::Deserialize;
use std::path::Path;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Row {
    id: String,
    path: String,
    provider_type: i32,
    mime_type: Option<String>,
}

pub(in crate::features::services::files) fn kind(provider_type: i32, mime: Option<&str>) -> Option<DataType> {
    match provider_type {
        1 => Some(DataType::Image),
        2 => Some(DataType::Audio),
        3 => Some(DataType::Video),
        _ if mime.is_some_and(plain_libs::media::documents::is_document_mime) => Some(DataType::Doc),
        _ => None,
    }
}

pub(super) fn identities(facts: plain_libs::serde_json::Value) -> plain_libs::anyhow::Result<Vec<Identity>> {
    let rows: Vec<Row> = plain_libs::serde_json::from_value(facts)?;
    Ok(rows
        .into_iter()
        .filter_map(|row| {
            let kind = kind(row.provider_type, row.mime_type.as_deref())?;
            Some(Identity {
                media_type: kind.kind(),
                file_id: row.id,
                path: row.path,
            })
        })
        .collect())
}

#[derive(Clone)]
pub(super) struct PreviewPath {
    path: String,
    size: u64,
    modified: i64,
}

impl PreviewPath {
    fn from_row(row: &Value) -> Option<Self> {
        let path = row["path"].as_str()?;
        if !Path::new(path).is_absolute() || path.contains("!zip!/") {
            return None;
        }
        Some(Self {
            path: path.to_owned(),
            size: row["size"].as_u64()?,
            modified: DateTime::parse_from_rfc3339(row["updatedAt"].as_str()?)
                .ok()?.timestamp(),
        })
    }
}

impl super::FilePlatform {
    pub fn remember_preview_paths(&self, rows: &[Value]) {
        if !self.host.uses_system_media_catalog() {
            return;
        }
        let mut paths = self.preview_paths.lock().unwrap();
        for row in rows {
            let Some(id) = row["id"].as_str() else { continue };
            if let Some(path) = PreviewPath::from_row(row) {
                paths.insert(id.to_owned(), path);
            } else {
                paths.remove(id);
            }
        }
    }

    pub(in crate::features::services::files) fn listed_thumbnail(&self, id: &str) -> Option<File> {
        if !self.host.uses_system_media_catalog() {
            return None;
        }
        let entry = self.preview_paths.lock().unwrap().get(id)?.clone();
        let path = Path::new(&entry.path);
        let metadata = path.symlink_metadata().ok()?;
        if !metadata.is_file() || metadata.len() != entry.size
            || DateTime::<Utc>::from(metadata.modified().ok()?).timestamp() != entry.modified
        {
            return None;
        }
        Some(File {
            name: path.file_name()?.to_str()?.to_owned(),
            path: entry.path,
            media_id: id.to_owned(),
        })
    }
}

#[cfg(test)]
#[path = "../../../../../../tests/plain-rs/unit/features/services/files/platform/media_rows.rs"]
mod tests;
