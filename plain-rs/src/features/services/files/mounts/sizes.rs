use super::mounted_path;
use crate::features::services::files::platform::FilePlatform;
use crate::infrastructure::events::WsEvent;
use plain_libs::{anyhow::Result, filesystem::browse::ExcludedPaths, serde_json::Value};
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
};
use tokio::sync::broadcast::Sender;

pub enum SizeRequest<'a> {
    Cached,
    Open(&'a Sender<WsEvent>),
    Update(&'a Sender<WsEvent>),
    Refresh(&'a Sender<WsEvent>),
}

#[derive(Default)]
pub(crate) struct Sizes {
    roots: HashMap<PathBuf, Size>,
    running: bool,
}

#[derive(Default)]
struct Size {
    bytes: Option<i64>,
    dirty: bool,
    queued: bool,
}

impl FilePlatform {
    pub fn invalidate_mount_size(&self, path: &Path) {
        for (root, size) in &mut self.mount_sizes.lock().unwrap().roots {
            if path.starts_with(root) || root.starts_with(path) {
                size.dirty = true;
            }
        }
    }

    pub async fn mounts_with_sizes(&self, request: SizeRequest<'_>) -> Result<Value> {
        let mut mounts = self.mounts().await?;
        let rows = mounts.as_array_mut().unwrap();
        let mut cache = self.mount_sizes.lock().unwrap();
        let folders = rows
            .iter_mut()
            .filter(|m| m["driveType"] == "APP" || m["bookmarkId"].is_string());
        let mut current = HashMap::new();
        for mount in folders {
            let Some(path) = mounted_path(mount) else {
                continue;
            };
            let size = current.entry(path.to_owned()).or_insert_with(|| {
                let mut size = cache.roots.remove(path).unwrap_or_else(|| Size {
                    queued: true,
                    ..Size::default()
                });
                if matches!(request, SizeRequest::Refresh(_))
                    || (size.dirty && matches!(request, SizeRequest::Open(_)))
                {
                    size.queued = true;
                }
                size
            });
            mount["usedBytes"] = size.bytes.into();
        }
        cache.roots = current;
        if let SizeRequest::Open(events)
        | SizeRequest::Update(events)
        | SizeRequest::Refresh(events) = request
            && !cache.running
            && cache.roots.values().any(|s| s.queued)
        {
            cache.running = true;
            let sizes = self.mount_sizes.clone();
            let excluded = self.protected_files();
            let events = events.clone();
            tokio::task::spawn_blocking(move || run(sizes, excluded, events));
        }
        Ok(mounts)
    }
}

fn run(sizes: Arc<Mutex<Sizes>>, excluded: ExcludedPaths, events: Sender<WsEvent>) {
    loop {
        let root = {
            let mut cache = sizes.lock().unwrap();
            let Some((root, size)) = cache.roots.iter_mut().find(|(_, size)| size.queued) else {
                cache.running = false;
                return;
            };
            size.queued = false;
            size.dirty = false;
            root.clone()
        };
        let result = directory_bytes(&root, &excluded);
        let mut cache = sizes.lock().unwrap();
        let Some(size) = cache.roots.get_mut(&root) else {
            continue;
        };
        match result {
            Ok(bytes) => {
                size.bytes = Some(bytes);
                let _ = events.send(WsEvent::volume_changed());
            }
            Err(error) => {
                size.dirty = true;
                log::warn!("Failed to count directory bytes: {error:#}");
            }
        }
    }
}

fn directory_bytes(root: &Path, excluded: &ExcludedPaths) -> Result<i64> {
    let mut bytes = 0i64;
    plain_libs::file_walk::walk_files(
        root,
        |path| {
            excluded.contains(path) || path.file_name().is_some_and(|name| name == ".plain-trash")
        },
        || false,
        |path| {
            let len = std::fs::symlink_metadata(path)?.len();
            bytes = bytes
                .checked_add(i64::try_from(len)?)
                .ok_or_else(|| plain_libs::anyhow::anyhow!("Directory size overflow"))?;
            Ok(())
        },
    )?;
    Ok(bytes)
}
