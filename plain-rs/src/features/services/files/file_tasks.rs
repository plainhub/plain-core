use crate::features::files::tasks::{
    CompletedOp, Events, FileTask, FileTaskOp, FileTaskStatus, FileTaskType, HookResult, Hooks,
    Identity, MoveSnapshot, PrepareResult, Service, TaskRun,
};
use super::file_task_media;
use crate::features::access_error::AccessErrorCode;
use crate::features::services::files::platform::FilePlatform;
use crate::infrastructure::db::Db;
use crate::infrastructure::events::WsEvent;
use plain_libs::anyhow::{Result, anyhow, bail};
use std::{
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
};
use tokio::sync::broadcast;
pub struct FileTasks {
    media_actions: Arc<super::media_actions::MediaActions>,
    deletion_lock: tokio::sync::Mutex<()>,
    service: Mutex<Option<Arc<Service>>>,
    hooks: Arc<NativeHooks>,
}
impl FileTasks {
    pub fn new(
        media_actions: Arc<super::media_actions::MediaActions>,
        platform: Arc<FilePlatform>,
        events: broadcast::Sender<WsEvent>,
        audio: Arc<crate::features::services::audio::host::Audio>,
        index: Arc<crate::features::services::images::index::ImageIndex>,
        prefs: Arc<crate::features::prefs::Prefs>,
        duration_cache: Arc<crate::features::media::duration_cache::DurationCache>,
    ) -> Self {
        Self {
            media_actions,
            hooks: Arc::new(NativeHooks {
                platform,
                events,
                audio,
                index,
                prefs,
                duration_cache,
            }),
            deletion_lock: tokio::sync::Mutex::new(()),
            service: Mutex::new(None),
        }
    }
    pub async fn external_move(
        &self,
        source: &Path,
        destination: &Path,
        items: Option<Vec<Identity>>,
    ) -> Result<bool> {
        let _lock = self.deletion_lock.lock().await;
        self.hooks
            .platform
            .authorize_metadata_paths(&[
                source.to_string_lossy().into_owned(),
                destination.to_string_lossy().into_owned(),
            ])
            .await?;
        self.hooks
            .platform
            .authorize(&destination.to_string_lossy(), false)
            .await?;
        match tokio::fs::symlink_metadata(source).await {
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => return Err(error.into()),
            Ok(_) => bail!("external move source still exists"),
        }
        tokio::fs::symlink_metadata(destination).await?;
        let source = source
            .to_str()
            .ok_or_else(|| anyhow!("invalid external source encoding"))?;
        let destination = destination
            .to_str()
            .ok_or_else(|| anyhow!("invalid external destination encoding"))?;
        let paired_rename = items.is_none();
        let mut snapshot = MoveSnapshot { root: source.to_owned(), items: items.unwrap_or_default() };
        let op = CompletedOp {
            src: source.to_owned(),
            dst: destination.to_owned(),
        };
        for item in &snapshot.items {
            Path::new(&item.path).strip_prefix(source)?;
        }
        if self.hooks.prepare_move(&op, &mut snapshot, paired_rename).await? {
            return Ok(true);
        }
        for batch in snapshot.items.chunks(64) {
            let mut paths = Vec::with_capacity(batch.len() * 2);
            for item in batch {
                paths.push(item.path.clone());
                paths.push(file_task_media::moved_path(&item.path, source, destination)?);
            }
            self.hooks.platform.scan(&paths).await?;
        }
        self.hooks.rebind_move(&op, &snapshot).await?;
        crate::features::services::files::catalog_events::publish(
            &self.hooks.events,
            snapshot.items.iter().map(|item| item.media_type),
        );
        Ok(false)
    }

    pub async fn external_replace(
        &self,
        previous: Identity,
        current: &Identity,
    ) -> Result<()> {
        if previous.path != current.path || current.file_id.is_empty() {
            bail!("invalid replacement media receipt");
        }
        self.hooks.platform.authorize(&current.path, false).await?;
        if previous.media_type == current.media_type && previous.file_id == current.file_id {
            return Ok(());
        }
        let _lock = self.deletion_lock.lock().await;
        let op = CompletedOp {
            src: previous.path.clone(),
            dst: current.path.clone(),
        };
        let mut snapshot = MoveSnapshot { root: previous.path.clone(), items: vec![previous.clone()] };
        self.hooks.prepare_move(&op, &mut snapshot, false).await?;
        if previous.media_type == current.media_type {
            self.hooks.rebind_move(&op, &snapshot).await?;
        } else {
            let index = self.hooks.index.clone();
            let prefs = self.hooks.prefs.clone();
            self.hooks
                .audio
                .run(move |db, engine| {
                    let before = crate::features::media::audio::playback::snapshot(db)?;
                    let item = crate::features::files::deletes::Item {
                        media_type: previous.media_type,
                        id: previous.file_id,
                        path: previous.path,
                    };
                    index.update_cache(|db| {
                        crate::features::files::deletes::retire_identity(db, &item)
                    })?;
                    if item.media_type == 1 && before.path == item.path {
                        crate::features::media::audio::commands::clear_engine(db, &prefs, engine)?;
                    }
                    Ok(())
                })
                .await
                .map_err(|error| anyhow!(error.to_string()))?;
        }
        Ok(())
    }

    pub async fn external_remove(
        &self,
        root: &Path,
        items: Vec<Identity>,
    ) -> Result<()> {
        let _lock = self.deletion_lock.lock().await;
        let root = root
            .to_str()
            .ok_or_else(|| anyhow!("invalid external path encoding"))?;
        let mut paths = items
            .iter()
            .map(|item| item.path.clone())
            .collect::<Vec<_>>();
        paths.push(root.to_owned());
        paths.sort();
        paths.dedup();
        let types = items.iter().map(|item| item.media_type).collect::<Vec<_>>();
        let outcome = plain_libs::filesystem::deletion::Outcome {
            removed: true,
            paths,
            failures: Vec::new(),
        };
        self.finish_deletion(root, root, items, &outcome)
            .await?;
        crate::features::services::files::catalog_events::publish(
            &self.hooks.events,
            types,
        );
        Ok(())
    }

    fn service(&self) -> Result<Arc<Service>> {
        let mut service = self
            .service
            .lock()
            .map_err(|_| anyhow!("file task service poisoned"))?;
        if let Some(service) = service.as_ref() {
            return Ok(service.clone());
        }
        tokio::runtime::Handle::try_current()?;
        let next = Arc::new(Service::with_hooks(
            Arc::new(Changes {
                events: self.hooks.events.clone(),
            }),
            self.hooks.clone(),
        ));
        *service = Some(next.clone());
        Ok(next)
    }
    pub async fn create(
        &self,
        client_id: &str,
        kind: FileTaskType,
        ops: Vec<FileTaskOp>,
    ) -> Result<TaskRun> {
        if client_id.is_empty() {
            bail!(AccessErrorCode::Unauthorized);
        }
        if ops.is_empty()
            || ops.iter().any(|op| {
                !PathBuf::from(&op.src).is_absolute() || !PathBuf::from(&op.dst).is_absolute()
            })
        {
            bail!("absolute file paths required");
        }
        self.hooks.authorize(kind, &ops).await?;
        preflight_sources(&ops).await?;
        self.service()?.create(client_id, kind, ops)
    }
    pub async fn execute(
        &self,
        client_id: &str,
        kind: FileTaskType,
        ops: Vec<FileTaskOp>,
    ) -> Result<FileTask> {
        self.create(client_id, kind, ops).await?.wait().await
    }
    pub fn enqueue(
        &self,
        client_id: &str,
        kind: FileTaskType,
        paths: Vec<String>,
        job: impl std::future::Future<Output = (Vec<String>, Result<()>)> + Send + 'static,
    ) -> Result<FileTask> {
        Ok(self.service()?.enqueue(client_id, kind, paths, job)?.task)
    }
    pub fn prepare_directory_download(
        self: &Arc<Self>,
        state: crate::runtime::Runtime,
        client_id: &str,
        path: String,
    ) -> Result<FileTask> {
        self.service()?.prepare_download(client_id, path.clone(), move |id| {
            Box::pin(async move {
                super::archive_downloads::prepare_directory_task(&state, path, id).await
            })
        })
    }

    pub(crate) fn download_archive(
        &self,
        client_id: &str,
        id: &str,
    ) -> Result<super::archives::TaskArchive> {
        self.service()?.download_archive(client_id, id)
    }

    pub fn delete_finished(&self, client_id: &str, query: &str) -> Result<bool> {
        let deleted = self.service()?.delete_finished(client_id, query)?;
        if deleted {
            file_tasks_changed(&self.hooks.events);
        }
        Ok(deleted)
    }
    pub async fn copy_to_directory(
        &self,
        client_id: &str,
        src: String,
        directory: String,
        name: String,
    ) -> Result<String> {
        let directory = named_directory(&directory, &name)?;
        let src = plain_libs::utils::file_uri::local_path(&src)
            .map_err(plain_libs::anyhow::Error::msg)?;
        let destination = directory.join(name);
        let destination = tokio::task::spawn_blocking(move || {
            plain_libs::utils::unique_path::unique_sibling(&destination)
        })
        .await??;
        let task = self
            .execute(
                client_id,
                FileTaskType::Copy,
                vec![FileTaskOp {
                    src,
                    dst: destination.to_string_lossy().into_owned(),
                    overwrite: false,
                }],
            )
            .await?;
        if task.status == FileTaskStatus::Error {
            bail!(task.error);
        }
        task.completed_ops
            .into_iter()
            .next()
            .map(|operation| operation.dst)
            .ok_or_else(|| anyhow!("copy task completed without a destination path"))
    }
    pub async fn list(&self, client_id: String, query: String) -> Result<Vec<FileTask>> {
        let service = self.service()?;
        tokio::task::spawn_blocking(move || service.list(&client_id, &query)).await?
    }
}
async fn preflight_sources(ops: &[FileTaskOp]) -> Result<()> {
    let sources = ops.iter().map(|op| op.src.clone()).collect::<Vec<_>>();
    tokio::task::spawn_blocking(move || -> Result<()> {
        for source in sources {
            std::fs::metadata(source)?;
        }
        Ok(())
    })
    .await?
}

pub fn named_directory(directory: &str, name: &str) -> Result<PathBuf> {
    if name.is_empty() || matches!(name, "." | "..") || name.contains(['/', '\\', '\0']) {
        bail!("invalid file name");
    }
    let directory = PathBuf::from(directory);
    if !directory.is_absolute() {
        bail!("absolute destination directory required");
    }
    Ok(directory)
}

struct Changes {
    events: broadcast::Sender<WsEvent>,
}
fn file_tasks_changed(events: &broadcast::Sender<WsEvent>) {
    let _ = events.send(WsEvent::broadcast("FILE_TASKS_CHANGED", "{}".into()));
}
impl Events for Changes {
    fn changed(&self, task: &FileTask) {
        file_tasks_changed(&self.events);
        if matches!(task.status, FileTaskStatus::Done | FileTaskStatus::Error)
            && !task.completed_ops.is_empty()
        {
            let _ = self.events.send(WsEvent::volume_changed());
        }
    }
}
struct NativeHooks {
    events: broadcast::Sender<WsEvent>,
    duration_cache: Arc<crate::features::media::duration_cache::DurationCache>,
    platform: Arc<FilePlatform>,
    audio: Arc<crate::features::services::audio::host::Audio>,
    index: Arc<crate::features::services::images::index::ImageIndex>,
    prefs: Arc<crate::features::prefs::Prefs>,
}
impl Hooks for NativeHooks {
    fn prepare<'a>(&'a self, kind: FileTaskType, op: &'a FileTaskOp) -> PrepareResult<'a> {
        Box::pin(async move {
            if kind == FileTaskType::Move {
                file_task_media::prepare(&self.platform, op).await
            } else {
                Ok(MoveSnapshot::default())
            }
        })
    }
    fn completed<'a>(
        &'a self,
        kind: FileTaskType,
        op: &'a CompletedOp,
        mut snapshot: MoveSnapshot,
        renamed: bool,
    ) -> HookResult<'a> {
        Box::pin(async move {
            if kind == FileTaskType::Move && self.prepare_move(op, &mut snapshot, renamed).await? {
                return Ok(());
            }
            self.scan_completed(kind, op).await?;
            if kind == FileTaskType::Move {
                self.rebind_move(op, &snapshot).await?;
            }
            Ok(())
        })
    }
    fn authorize<'a>(&'a self, kind: FileTaskType, ops: &'a [FileTaskOp]) -> HookResult<'a> {
        Box::pin(async move { self.platform.authorize_task(kind, ops).await })
    }
}
impl NativeHooks {
    async fn prepare_move(&self, op: &CompletedOp, snapshot: &mut MoveSnapshot, renamed: bool) -> Result<bool> {
        use crate::infrastructure::db::files::{PathChange, PathUpdate};
        let destination = file_task_media::normalized(Path::new(&op.dst)).await?;
        let source = snapshot.root.clone();
        let db = self.platform.db.clone();
        let native = !self.platform.host.uses_system_media_catalog();
        let cache = self.duration_cache.clone();
        let paths = [op.src.clone(), op.dst.clone(), source, destination];
        let (update, paths) = tokio::task::spawn_blocking(move || -> Result<_> {
            let [_, _, source, destination] = &paths;
            let update = if native {
                Some(db.finish_file_path_change(source, destination, PathChange::Move, renamed, None)?)
            } else { None };
            cache.invalidate_paths(&[], &paths)?;
            Ok((update, paths))
        }).await??;
        let kinds = match update {
            Some(PathUpdate::Directory(kinds)) => kinds,
            Some(PathUpdate::Individual(rows)) => {
                if snapshot.items.is_empty() {
                    snapshot.items = file_task_media::catalog_identities(rows);
                }
                return Ok(false);
            }
            None => return Ok(false),
        };
        self.platform.invalidate_mount_size(Path::new(&op.src));
        self.platform.invalidate_mount_size(Path::new(&op.dst));
        super::catalog_events::publish(&self.events, kinds.into_iter().map(|kind| kind.data_type().kind()));
        let prefs = self.prefs.clone();
        let index = self.index.clone();
        self.audio.run(move |db, engine| {
            index.update_cache(|_| Ok(()))?;
            let before = crate::features::media::audio::playback::snapshot(db)?;
            for pair in paths.chunks_exact(2) {
                if let Ok(relative) = Path::new(&before.path).strip_prefix(&pair[0]) {
                    let path = Path::new(&pair[1]).join(relative);
                    db.audio().update(|state| state.select(&path.to_string_lossy()))?;
                    crate::features::media::audio::commands::clear_engine(db, &prefs, engine)?;
                    break;
                }
            }
            Ok(())
        }).await?;
        Ok(true)
    }
    async fn rebind_move(
        &self,
        op: &CompletedOp,
        snapshot: &MoveSnapshot,
    ) -> Result<()> {
        let change = crate::features::services::files::file_task_media::resolve(
            &self.platform,
            &op.dst,
            snapshot,
        )
        .await?;
        let removed_sources = change
            .bindings
            .iter()
            .map(|binding| binding.source_path.clone())
            .collect::<Vec<_>>();
        let raw_source = op.src.clone();
        let raw_destination = op.dst.clone();
        let prefs = self.prefs.clone();
        let index = self.index.clone();
        self.audio
            .run(move |db, engine| {
                use crate::features::files::moves as media_moves;
                use crate::features::media::audio::playback as audio_playback;
                let before = audio_playback::snapshot(db)?;
                let source_prefix = format!("{}/", change.source_root.trim_end_matches('/'));
                let moved_audio = !before.path.is_empty()
                    && (before.path == change.source_root
                        || before.path.starts_with(&source_prefix)
                        || before.path == raw_source
                        || before
                            .path
                            .starts_with(&format!("{}/", raw_source.trim_end_matches('/'))));
                let rebind = |db: &Db| {
                    media_moves::rebind_with_aliases(
                        db,
                        &change.bindings,
                        &change.source_root,
                        &change.destination_root,
                        &[(raw_source, raw_destination)],
                    )
                };
                index.update_cache(rebind)?;
                if moved_audio {
                    use crate::features::media::audio::commands;
                    commands::clear_engine(db, &prefs, engine)?;
                }
                Ok(())
            })
            .await
            .map_err(|e| anyhow!(e.to_string()))?;
        self.platform.forget_removed(removed_sources).await?;
        Ok(())
    }
    async fn scan_completed(&self, kind: FileTaskType, op: &CompletedOp) -> Result<()> {
        let root = PathBuf::from(&op.dst);
        self.platform.invalidate_mount_size(&root);
        if kind == FileTaskType::Move {
            self.platform.invalidate_mount_size(Path::new(&op.src));
        }
        let mut walker = if self.platform.host.uses_system_media_catalog() {
            crate::features::services::files::file_task_walk::FileWalker::new(&root)
        } else {
            crate::features::services::files::file_task_walk::FileWalker::entries(&root)
        };
        let mut batch = Vec::new();
        while let Some(path) = walker.next().await? {
            let path = path.to_str().ok_or_else(|| anyhow!("invalid path encoding"))?;
            batch.push(path.to_owned());
            if kind == FileTaskType::Move {
                batch.push(file_task_media::moved_path(path, &op.dst, &op.src)?);
            }
            if batch.len() >= 128 {
                self.platform.scan(&batch).await?;
                batch.clear();
            }
        }
        if !batch.is_empty() {
            self.platform.scan(&batch).await?;
        }
        Ok(())
    }
}

pub mod mutations;

mod provider_trash;
mod trash;

#[cfg(test)]
#[path = "../../../../../tests/plain-rs/unit/features/services/files/file_tasks.rs"]
mod tests;
