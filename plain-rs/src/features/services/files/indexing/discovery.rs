use crate::features::services::files::mounts::{mount_id, mounted_path};
use crate::infrastructure::db::{FileIndexMode, VolumeRow};
use crate::runtime::Runtime;
use std::collections::HashMap;

pub struct DiscoveredVolumes {
    pub volumes: Vec<VolumeRow>,
    pub bookmarked: Vec<String>,
    pub mount_ids: HashMap<String, Vec<String>>,
}

pub async fn discover(state: &Runtime) -> Result<DiscoveredVolumes, String> {
    state.native_client_id()?;
    let facts = state
        .file_platform
        .mount_facts()
        .await
        .map_err(|error| error.to_string())?;
    let db = state.db.clone();
    tokio::task::spawn_blocking(move || {
        let mounts = facts.as_array().ok_or("Invalid storage volume facts")?;
        let mut mount_ids = HashMap::<String, Vec<String>>::new();
        let mut grants = HashMap::<String, Vec<String>>::new();
        for mount in mounts.iter().filter(|mount| mount["driveType"] != "APP") {
            let Some(path) = mounted_path(mount) else {
                continue;
            };
            if let Some(id) = db
                .register_volume(path)
                .map_err(|error| error.to_string())?
            {
                if mount["bookmarkId"].is_string() {
                    grants
                        .entry(id.clone())
                        .or_default()
                        .push(path.to_string_lossy().into_owned());
                }
                mount_ids.entry(id).or_default().push(mount_id(mount));
            }
        }
        db.refresh_volume_availability()
            .map_err(|error| error.to_string())?;
        let mut volumes = db.volumes().map_err(|error| error.to_string())?;
        let mut bookmarked = Vec::new();
        for volume in &mut volumes {
            if volume.index_mode == FileIndexMode::Unconfigured
                && let Some(paths) = grants.remove(&volume.id)
            {
                volume.included_dirs = super::directories::volume_directories(volume, paths)?;
                volume.index_mode = FileIndexMode::Allowlist;
                bookmarked.extend(crate::features::files::index_scope::source_directories(
                    std::slice::from_ref(volume),
                ));
            }
        }
        Ok(DiscoveredVolumes {
            volumes,
            mount_ids,
            bookmarked,
        })
    })
    .await
    .map_err(|error| error.to_string())?
}
