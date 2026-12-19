use super::archive_operations;
use crate::runtime::Runtime as CoreRuntime;
use std::{
    io::{Seek, SeekFrom},
    path::{Path, PathBuf},
    sync::Arc,
};
use tokio::sync::{OwnedSemaphorePermit, Semaphore, watch};

pub struct Archives {
    previews: Arc<plain_libs::utils::keyed_locks::KeyedLocks>,
    cache: crate::infrastructure::cache_paths::CachePaths,
    gate: Arc<Semaphore>,
}

impl Archives {
    pub fn new(cache: crate::infrastructure::cache_paths::CachePaths) -> Self {
        // Only task downloads from a previous Core run belong in this directory.
        let stale = task_download_root(cache.root());
        if let Err(error) = std::fs::remove_dir_all(&stale) {
            if error.kind() != std::io::ErrorKind::NotFound {
                log::warn!("Could not clean previous ZIP downloads: {error}");
            }
        }
        Self {
            previews: Arc::new(plain_libs::utils::keyed_locks::KeyedLocks::new()),
            cache,
            gate: Arc::new(Semaphore::new(1)),
        }
    }

    pub async fn preview(
        &self,
        platform: &crate::features::services::files::platform::FilePlatform,
        reference: String,
    ) -> Result<PathBuf, String> {
        let (archive, _) = reference
            .split_once("!zip!/")
            .ok_or("Archive entry reference required")?;
        platform
            .authorize(archive, false)
            .await
            .map_err(|error| error.to_string())?;
        let (_, name) = reference
            .split_once("!zip!/")
            .ok_or("Archive entry reference required")?;
        let reference = format!("{archive}!zip!/{}", name.trim_matches('/'));
        let cache = self.cache.shared_previews().join("archives");
        let previews = self.previews.clone();
        tokio::spawn(async move {
            previews
                .with_lock(reference.clone(), async move {
                    tokio::task::spawn_blocking(move || {
                        crate::features::services::files::zip_entries::extract(&cache, &reference)
                    })
                    .await
                    .map_err(|error| error.to_string())?
                })
                .await
        })
        .await
        .map_err(|error| error.to_string())?
    }

    pub fn acquire(&self) -> Option<OwnedSemaphorePermit> {
        self.gate.clone().try_acquire_owned().ok()
    }

    pub(crate) async fn wait_for_slot(&self) -> OwnedSemaphorePermit {
        self.gate.clone().acquire_owned().await.expect("archive gate is never closed")
    }

    pub async fn build(
        &self,
        items: Vec<(PathBuf, String)>,
        permit: OwnedSemaphorePermit,
        stop: watch::Receiver<bool>,
    ) -> Result<ArchiveReader, String> {
        self.build_with_inputs(items, permit, stop, (), None, false)
            .await
    }

    pub(super) async fn build_with_inputs<Inputs: Send + 'static>(
        &self,
        items: Vec<(PathBuf, String)>,
        permit: OwnedSemaphorePermit,
        stop: watch::Receiver<bool>,
        input_guard: Inputs,
        photos: Option<CoreRuntime>,
        task_download: bool,
    ) -> Result<ArchiveReader, String> {
        ensure_running(&stop)?;
        let directory = if task_download {
            task_download_root(self.cache.root())
        } else {
            self.cache.root().join("archives")
        };
        let runtime = tokio::runtime::Handle::current();
        let cancel = archive_operations::Cancel(Arc::default());
        let canceled = cancel.0.clone();
        let worker_stop = stop.clone();
        let (file, staging, size, permit) = crate::features::files::tasks::archive_worker(move || {
            let _input_guard = input_guard;
            let _permit = permit;
            let (file, staging) = build_archive(
                &directory,
                items,
                photos.as_ref().map(|photos| (&runtime, photos)),
                &worker_stop,
                &canceled,
            )?;
            let size = file.metadata()?.len();
            Ok::<_, plain_libs::anyhow::Error>((file, staging, size, _permit))
        })
        .await
        .map_err(|error| error.to_string())?
        .map_err(|error| error.to_string())?;
        let reader = ArchiveReader {
            file: Some(tokio::fs::File::from_std(file)),
            _staging: staging,
            size,
            _permit: permit,
            stop,
        };
        ensure_running(&reader.stop)?;
        Ok(reader)
    }
}

pub const TASK_DOWNLOAD_TARGET: &str = "cache://archives/";

pub(super) fn task_download_root(cache: &Path) -> PathBuf {
    cache.join("archives").join("task-downloads")
}

#[derive(Clone, Debug)]
pub struct TaskArchive {
    file: Arc<StagedFile>,
    pub name: String,
}

impl TaskArchive {
    pub fn path(&self) -> &Path {
        &self.file.0
    }
}

#[derive(Debug)]
struct StagedFile(PathBuf);
impl Drop for StagedFile {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

pub struct ArchiveReader {
    file: Option<tokio::fs::File>,
    _staging: StagedFile,
    pub size: u64,
    _permit: OwnedSemaphorePermit,
    stop: watch::Receiver<bool>,
}

impl ArchiveReader {
    pub(super) fn retain_for_task(
        mut self,
        cache: &Path,
        task_id: &str,
        name: String,
    ) -> std::io::Result<TaskArchive> {
        self.file.take();
        let root = task_download_root(cache);
        std::fs::create_dir_all(&root)?;
        let path = root.join(format!("{task_id}.zip"));
        std::fs::rename(&self._staging.0, &path)?;
        Ok(TaskArchive {
            file: Arc::new(StagedFile(path)),
            name,
        })
    }

    pub fn into_stream(self) -> impl futures_util::Stream<Item = Result<bytes::Bytes, String>> {
        futures_util::stream::try_unfold(self, |mut reader| async move {
            reader.read().await.map(|chunk| chunk.map(|bytes| (bytes::Bytes::from(bytes), reader)))
        })
    }

    pub async fn read(&mut self) -> Result<Option<Vec<u8>>, String> {
        use tokio::io::AsyncReadExt;
        ensure_running(&self.stop)?;
        let Some(file) = self.file.as_mut() else {
            return Ok(None);
        };
        let mut buffer = vec![0; 64 * 1024];
        let read = match file.read(&mut buffer).await {
            Ok(read) => read,
            Err(error) => {
                self.file.take();
                return Err(error.to_string());
            }
        };
        if read == 0 {
            self.file.take();
            return Ok(None);
        }
        buffer.truncate(read);
        Ok(Some(buffer))
    }
}

impl Drop for ArchiveReader {
    fn drop(&mut self) {
        self.file.take();
    }
}

fn ensure_running(stop: &watch::Receiver<bool>) -> Result<(), String> {
    if *stop.borrow() || stop.has_changed().is_err() {
        return Err("Rust core stopped".into());
    }
    Ok(())
}

pub(super) fn photo_path(path: &Path) -> Option<&str> {
    path.to_str().filter(|path| path.starts_with("ph://"))
}

fn build_archive(
    directory: &Path,
    items: Vec<(PathBuf, String)>,
    photos: Option<(&tokio::runtime::Handle, &CoreRuntime)>,
    stop: &watch::Receiver<bool>,
    canceled: &std::sync::atomic::AtomicBool,
) -> plain_libs::anyhow::Result<(std::fs::File, StagedFile)> {
    plain_libs::anyhow::ensure!(!items.is_empty(), "nothing to zip");
    let items = items
        .into_iter()
        .map(|(source, name)| {
            let name = if name.is_empty() {
                source
                    .file_name()
                    .and_then(|name| name.to_str())
                    .ok_or_else(|| plain_libs::anyhow::anyhow!("Invalid archive entry name"))?
                    .to_owned()
            } else {
                name
            };
            plain_libs::anyhow::ensure!(
                !name.is_empty()
                    && !name.contains(['\\', '\0', ':'])
                    && name.split('/').all(|part| !matches!(part, "." | ".."))
                    && Path::new(&name)
                        .components()
                        .all(|part| matches!(part, std::path::Component::Normal(_))),
                "Invalid archive entry name"
            );
            Ok((source, name))
        })
        .collect::<plain_libs::anyhow::Result<Vec<_>>>()?;
    std::fs::create_dir_all(directory)?;
    let path = directory.join(format!("archive-{}.tmp", plain_libs::utils::uuid::Uuid::new_v4()));
    let staging = StagedFile(path.clone());
    let file = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create_new(true)
        .open(&path)?;
    let mut writer = plain_libs::zip::ZipWriter::new(file);
    let options = plain_libs::zip::write::SimpleFileOptions::default()
        .compression_method(plain_libs::zip::CompressionMethod::Deflated);
    for (source, entry_name) in items {
        archive_operations::running(stop, canceled).map_err(plain_libs::anyhow::Error::msg)?;
        if source.is_dir() {
            writer.add_directory(format!("{}/", entry_name.trim_end_matches('/')), options)?;
            continue;
        }
        let mut photo;
        let mut file;
        let mut reader: &mut dyn std::io::Read = if let Some(path) = photo_path(&source) {
            let (runtime, state) = photos
                .ok_or_else(|| plain_libs::anyhow::anyhow!("PhotoKit archive input is unavailable"))?;
            photo = runtime
                .block_on(super::photo_catalog::open_resource(
                    &state.db,
                    &state.resources,
                    path,
                    state.stop.clone(),
                ))
                .and_then(|file| file.into_reader())
                .map_err(plain_libs::anyhow::Error::msg)?;
            &mut photo
        } else {
            file = std::fs::File::open(&source)?;
            &mut file
        };
        writer.start_file(entry_name, options)?;
        archive_operations::copy(&mut reader, &mut writer, stop, canceled).map_err(plain_libs::anyhow::Error::msg)?;
    }
    let mut file = writer.finish()?;
    file.seek(SeekFrom::Start(0))?;
    Ok((file, staging))
}

#[cfg(test)]
#[path = "../../../../../tests/plain-rs/unit/features/services/files/archives.rs"]
mod tests;
