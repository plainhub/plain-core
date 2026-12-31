use super::archive_operations;
use crate::runtime::Runtime as CoreRuntime;
use std::{
    io::{self, Seek, SeekFrom, Write},
    path::{Path, PathBuf},
    sync::Arc,
};
use tokio::sync::{OwnedSemaphorePermit, Semaphore, mpsc};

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
        self.gate
            .clone()
            .acquire_owned()
            .await
            .expect("archive gate is never closed")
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

const CHUNK_SIZE: usize = 64 * 1024;

struct StreamWriter {
    tx: mpsc::Sender<bytes::Bytes>,
    buffer: Vec<u8>,
    position: u64,
}

impl Write for StreamWriter {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        let count = bytes.len().min(CHUNK_SIZE - self.buffer.len());
        if self.buffer.is_empty() {
            self.buffer.reserve_exact(CHUNK_SIZE);
        }
        self.buffer.extend_from_slice(&bytes[..count]);
        self.position += count as u64;
        if self.buffer.len() == CHUNK_SIZE {
            self.flush()?;
        }
        Ok(count)
    }

    fn flush(&mut self) -> io::Result<()> {
        if !self.buffer.is_empty() {
            self.tx
                .blocking_send(std::mem::take(&mut self.buffer).into())
                .map_err(|_| io::Error::from(io::ErrorKind::BrokenPipe))?;
        }
        Ok(())
    }
}

impl Seek for StreamWriter {
    fn seek(&mut self, offset: SeekFrom) -> io::Result<u64> {
        match offset {
            SeekFrom::Current(0) => Ok(self.position),
            _ => Err(io::Error::from(io::ErrorKind::Unsupported)),
        }
    }
}

pub(super) fn stream(
    state: CoreRuntime,
    items: Vec<(PathBuf, String)>,
    inputs: impl Send + 'static,
    permit: OwnedSemaphorePermit,
) -> impl futures_util::Stream<Item = Result<bytes::Bytes, String>> {
    let (tx, rx) = mpsc::channel(2);
    let cancel = archive_operations::Cancel(Default::default());
    let canceled = cancel.0.clone();
    let permit = Arc::new(permit);
    let worker_permit = permit.clone();
    let worker = crate::features::files::tasks::archive_worker(move || {
        let _permit = worker_permit;
        let _inputs = inputs;
        let output = StreamWriter {
            tx,
            buffer: Vec::new(),
            position: 0,
        };
        let writer = plain_libs::zip::ZipWriter::new_stream(output);
        write_archive(writer, items, &state, &canceled)?.flush()?;
        Ok::<_, plain_libs::anyhow::Error>(())
    });
    futures_util::stream::try_unfold((rx, worker, cancel, permit), |mut state| async move {
        if let Some(chunk) = state.0.recv().await {
            return Ok(Some((chunk, state)));
        }
        state
            .1
            .await
            .map_err(|error| error.to_string())?
            .map_err(|error| error.to_string())?;
        Ok(None)
    })
}

pub(super) fn photo_path(path: &Path) -> Option<&str> {
    path.to_str().filter(|path| path.starts_with("ph://"))
}

pub(super) fn validate_items(
    items: Vec<(PathBuf, String)>,
) -> plain_libs::anyhow::Result<Vec<(PathBuf, String)>> {
    plain_libs::anyhow::ensure!(!items.is_empty(), "nothing to zip");
    items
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
        .collect()
}

pub(super) fn build_task(
    state: &CoreRuntime,
    items: Vec<(PathBuf, String)>,
    task_id: String,
    name: String,
    canceled: &std::sync::atomic::AtomicBool,
) -> plain_libs::anyhow::Result<TaskArchive> {
    let directory = task_download_root(state.cache.root());
    std::fs::create_dir_all(&directory)?;
    let mut temporary = plain_libs::temporary::Builder::new().tempfile_in(&directory)?;
    let writer = plain_libs::zip::ZipWriter::new(temporary.as_file_mut());
    write_archive(writer, items, state, canceled)?;
    let path = directory.join(format!("{task_id}.zip"));
    temporary.persist(&path).map_err(|error| error.error)?;
    Ok(TaskArchive {
        file: Arc::new(StagedFile(path)),
        name,
    })
}

fn write_archive<W: Write + Seek>(
    mut writer: plain_libs::zip::ZipWriter<W>,
    items: Vec<(PathBuf, String)>,
    state: &CoreRuntime,
    canceled: &std::sync::atomic::AtomicBool,
) -> plain_libs::anyhow::Result<W> {
    let stop = &state.stop;
    let options = plain_libs::zip::write::SimpleFileOptions::default()
        .compression_method(plain_libs::zip::CompressionMethod::Deflated);
    for (index, (source, entry_name)) in items.into_iter().enumerate() {
        archive_operations::running(stop, canceled).map_err(plain_libs::anyhow::Error::msg)?;
        if source.is_dir() {
            writer.add_directory(format!("{}/", entry_name.trim_end_matches('/')), options)?;
            if index == 0 {
                writer.flush()?;
            }
            continue;
        }
        let mut photo;
        let mut file;
        let mut reader: &mut dyn std::io::Read = if let Some(path) = photo_path(&source) {
            photo = tokio::runtime::Handle::current()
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
        if index == 0 {
            writer.flush()?;
        }
        archive_operations::copy(&mut reader, &mut writer, stop, canceled)
            .map_err(plain_libs::anyhow::Error::msg)?;
    }
    Ok(writer.finish()?)
}

#[cfg(test)]
#[path = "../../../../../tests/plain-rs/unit/features/services/files/archives.rs"]
mod tests;
