use crate::features::access_error::AccessErrorCode;
use crate::features::services::files::archives::TaskArchive;
use plain_libs::anyhow::{Result, anyhow, bail};
use plain_libs::chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::{
    collections::{HashMap, VecDeque},
    future::Future,
    path::Path,
    pin::Pin,
    sync::{Arc, Mutex, OnceLock},
};
use tokio::sync::{mpsc, oneshot, watch};

tokio::task_local! {
    static DELETED: watch::Sender<bool>;
}

pub fn deleting() -> bool {
    DELETED.try_with(|signal| *signal.borrow()).unwrap_or(false)
}

pub(crate) fn archive_worker<T: Send + 'static>(
    work: impl FnOnce() -> T + Send + 'static,
) -> tokio::task::JoinHandle<T> {
    let signal = DELETED.try_with(Clone::clone).ok();
    tokio::task::spawn_blocking(move || match signal {
        Some(signal) => DELETED.sync_scope(signal, work),
        None => work(),
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
#[cfg_attr(feature = "graphql", derive(plain_graphql::Enum))]
pub enum FileTaskType {
    Copy,
    Move,
    Trash,
    Delete,
    Restore,
    CreateZip,
    ExtractZip,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
#[cfg_attr(feature = "graphql", derive(plain_graphql::Enum))]
pub enum FileTaskStatus {
    Queued,
    Running,
    Done,
    Error,
}

enum TaskFilter {
    Ids(Vec<String>),
    Status(FileTaskStatus),
}

impl TaskFilter {
    fn parse(query: &str) -> Result<Vec<Self>> {
        let fields = plain_libs::utils::search_dsl::parse(query);
        if fields.is_empty() && !query.trim().is_empty() {
            bail!("invalid file task query");
        }
        fields.into_iter().map(|field| match (field.name.as_str(), field.op.as_str()) {
            ("ids", "=") if field.value.split(',').all(|id| !id.is_empty()) =>
                Ok(Self::Ids(field.value.split(',').map(str::to_owned).collect())),
            ("status", "=") => Ok(Self::Status(match field.value.to_ascii_uppercase().as_str() {
                "QUEUED" => FileTaskStatus::Queued,
                "RUNNING" => FileTaskStatus::Running,
                "DONE" => FileTaskStatus::Done,
                "ERROR" => FileTaskStatus::Error,
                _ => bail!("invalid file task status"),
            })),
            _ => bail!("unsupported file task filter: {}", field.name),
        }).collect()
    }

    fn matches(&self, task: &FileTask) -> bool {
        match self {
            Self::Ids(ids) => ids.contains(&task.id),
            Self::Status(status) => task.status == *status,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FileTaskOp {
    pub src: String,
    pub dst: String,
    pub overwrite: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CompletedOp {
    pub src: String,
    pub dst: String,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FileTask {
    pub id: String,
    pub client_id: String,
    #[serde(rename = "type")]
    pub kind: FileTaskType,
    pub status: FileTaskStatus,
    pub error: String,
    pub total_bytes: i64,
    pub done_bytes: i64,
    pub total_items: i64,
    pub done_items: i64,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub completed_ops: Vec<CompletedOp>,
    pub source_paths: Vec<String>,
    pub completed_paths: Vec<String>,
    #[serde(skip)]
    deleted: watch::Sender<bool>,
    #[serde(skip)]
    download: Option<Arc<OnceLock<TaskArchive>>>,
}
impl FileTask {
    fn new(client_id: &str, kind: FileTaskType, source_paths: Vec<String>) -> Result<Self> {
        if client_id.is_empty() {
            bail!(AccessErrorCode::Unauthorized);
        }
        let now = Utc::now();
        Ok(Self {
            id: plain_libs::utils::uuid::Uuid::new_v4().into_string(),
            client_id: client_id.into(),
            kind,
            status: FileTaskStatus::Queued,
            error: String::new(),
            total_bytes: 0,
            done_bytes: 0,
            total_items: 0,
            done_items: 0,
            created_at: now,
            updated_at: now,
            completed_ops: Vec::new(),
            source_paths,
            completed_paths: Vec::new(),
            deleted: watch::Sender::default(),
            download: None,
        })
    }
}
pub trait Events: Send + Sync + 'static {
    fn changed(&self, task: &FileTask);
}
pub type HookResult<'a> = Pin<Box<dyn Future<Output = Result<()>> + Send + 'a>>;
#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Identity {
    pub media_type: i32,
    #[serde(rename = "mediaId")]
    pub file_id: String,
    pub path: String,
}
#[derive(Default)]
pub struct MoveSnapshot {
    pub root: String,
    pub items: Vec<Identity>,
}
pub type PrepareResult<'a> =
    Pin<Box<dyn Future<Output = Result<MoveSnapshot>> + Send + 'a>>;
pub trait Hooks: Send + Sync + 'static {
    fn prepare<'a>(&'a self, _: FileTaskType, _: &'a FileTaskOp) -> PrepareResult<'a> {
        Box::pin(async { Ok(MoveSnapshot::default()) })
    }
    fn completed<'a>(&'a self, _: FileTaskType, _: &'a CompletedOp, _: MoveSnapshot, _: bool) -> HookResult<'a> {
        Box::pin(async { Ok(()) })
    }
    fn authorize<'a>(&'a self, kind: FileTaskType, ops: &'a [FileTaskOp]) -> HookResult<'a>;
}
struct NoHooks;
impl Hooks for NoHooks {
    fn authorize<'a>(&'a self, _: FileTaskType, _: &'a [FileTaskOp]) -> HookResult<'a> {
        Box::pin(async { Ok(()) })
    }
}
type Job = Pin<Box<dyn Future<Output = (Vec<String>, Result<()>)> + Send>>;
enum Work {
    Transfer { ops: Vec<FileTaskOp>, rename: bool },
    Job(Job),
    Download(Box<crate::runtime::Runtime>),
}
struct Request {
    task: FileTask,
    work: Work,
    completion: oneshot::Sender<Result<FileTask>>,
}

#[derive(Debug)]
pub struct TaskRun {
    pub task: FileTask,
    completion: oneshot::Receiver<Result<FileTask>>,
}

impl TaskRun {
    pub async fn wait(self) -> Result<FileTask> {
        self.completion.await?
    }
}
#[derive(Default)]
struct Registry {
    rows: HashMap<String, FileTask>,
    pending: VecDeque<Request>,
}
type Tasks = Arc<Mutex<Registry>>;
pub struct Service {
    queue: mpsc::Sender<()>,
    tasks: Tasks,
    events: Arc<dyn Events>,
}
impl Service {
    pub fn new(events: Arc<dyn Events>) -> Self {
        Self::with_hooks(events, Arc::new(NoHooks))
    }
    pub fn with_hooks(events: Arc<dyn Events>, hooks: Arc<dyn Hooks>) -> Self {
        let (queue, mut receiver) = mpsc::channel(1);
        let tasks = Tasks::default();
        let state = tasks.clone();
        let emitter = events.clone();
        tokio::spawn(async move {
            while receiver.recv().await.is_some() {
                loop {
                    let request = state.lock().expect("file task state poisoned").pending.pop_front();
                    let Some(Request { task, work, completion }) = request else { break };
                    let result = DELETED.scope(task.deleted.clone(), execute(task, work, &state, &emitter, &hooks)).await;
                    let _ = completion.send(result);
                }
            }
        });
        Self {
            queue,
            tasks,
            events,
        }
    }
    pub fn create(
        &self,
        client_id: &str,
        kind: FileTaskType,
        ops: Vec<FileTaskOp>,
    ) -> Result<TaskRun> {
        if ops.is_empty() || !matches!(kind, FileTaskType::Copy | FileTaskType::Move) {
            bail!("invalid transfer task");
        }
        self.transfer(client_id, kind, ops, false)
    }
    pub fn rename(&self, client_id: &str, src: String, dst: String) -> Result<TaskRun> {
        let op = FileTaskOp { src, dst, overwrite: false };
        self.transfer(client_id, FileTaskType::Move, vec![op], true)
    }
    fn transfer(&self, client_id: &str, kind: FileTaskType, ops: Vec<FileTaskOp>, rename: bool) -> Result<TaskRun> {
        let paths = ops.iter().map(|op| op.src.clone()).collect();
        self.admit(FileTask::new(client_id, kind, paths)?, Work::Transfer { ops, rename })
    }
    pub fn enqueue(
        &self,
        client_id: &str,
        kind: FileTaskType,
        paths: Vec<String>,
        job: impl Future<Output = (Vec<String>, Result<()>)> + Send + 'static,
    ) -> Result<TaskRun> {
        self.admit(FileTask::new(client_id, kind, paths)?, Work::Job(Box::pin(job)))
    }

    pub(crate) fn prepare_download(
        &self,
        client_id: &str,
        path: String,
        state: crate::runtime::Runtime,
    ) -> Result<FileTask> {
        let mut task = FileTask::new(client_id, FileTaskType::CreateZip, vec![path])?;
        task.download = Some(Arc::new(OnceLock::new()));
        Ok(self.admit(task, Work::Download(Box::new(state)))?.task)
    }

    pub(crate) fn download_archive(&self, client_id: &str, task_id: &str) -> Result<TaskArchive> {
        let tasks = self.tasks.lock().map_err(|_| anyhow!("file task state poisoned"))?;
        tasks.rows.get(task_id)
            .filter(|task| task.client_id == client_id && task.status == FileTaskStatus::Done)
            .and_then(|task| task.download.as_ref()?.get())
            .cloned()
            .ok_or_else(|| anyhow!("Archive unavailable"))
    }

    pub(crate) async fn run_media(
        self: &Arc<Self>,
        client_id: &str,
        kind: FileTaskType,
        paths: Vec<String>,
        job: impl Future<Output = (Vec<String>, Result<()>)> + Send + 'static,
    ) -> Result<FileTask> {
        let task = FileTask::new(client_id, kind, paths)?;
        let service = self.clone();
        tokio::spawn(async move {
            DELETED.scope(task.deleted.clone(), run_job(task, job, &service.tasks, &service.events)).await
        }).await?
    }

    fn admit(&self, task: FileTask, work: Work) -> Result<TaskRun> {
        let mut registry = self.tasks.lock().map_err(|_| anyhow!("file task state poisoned"))?;
        if registry.pending.len() >= 32 {
            bail!("file task queue full");
        }
        // One pending wake drains the entire queue.
        if let Err(mpsc::error::TrySendError::Closed(_)) = self.queue.try_send(()) {
            bail!("file task queue closed");
        }
        let (completion, receipt) = oneshot::channel();
        registry.rows.insert(task.id.clone(), task.clone());
        registry.pending.push_back(Request { task: task.clone(), work, completion });
        drop(registry);
        self.events.changed(&task);
        Ok(TaskRun { task, completion: receipt })
    }
    #[cfg(test)]
    fn get(&self, id: &str) -> Result<Option<FileTask>> {
        Ok(self
            .tasks
            .lock()
            .map_err(|_| anyhow!("file task state poisoned"))?
            .rows.get(id)
            .cloned())
    }
    pub fn delete_tasks(&self, client_id: &str, query: &str) -> Result<bool> {
        if client_id.is_empty() {
            bail!(AccessErrorCode::Unauthorized);
        }
        let filters = TaskFilter::parse(query)?;
        if filters.is_empty() {
            bail!("query is required to delete file tasks");
        }
        let mut tasks = self.tasks.lock().map_err(|_| anyhow!("file task state poisoned"))?;
        let by_id = filters.iter().any(|filter| matches!(filter, TaskFilter::Ids(_)));
        let mut changed = false;
        tasks.rows.retain(|_, task| {
            if task.client_id != client_id || !filters.iter().all(|filter| filter.matches(task)) {
                return true;
            }
            if matches!(task.status, FileTaskStatus::Queued | FileTaskStatus::Running) {
                if !by_id {
                    return true;
                }
                task.deleted.send_replace(true);
            }
            changed = true;
            task.status == FileTaskStatus::Running
        });
        tasks.pending.retain(|request| !*request.task.deleted.borrow());
        Ok(changed)
    }
    pub fn list(&self, client_id: &str, query: &str) -> Result<Vec<FileTask>> {
        if client_id.is_empty() {
            bail!(AccessErrorCode::Unauthorized);
        }
        let filters = TaskFilter::parse(query)?;
        let mut tasks = self.tasks.lock().map_err(|_| anyhow!("file task state poisoned"))?
            .rows.values()
            .filter(|task| task.download.is_none() || task.client_id == client_id)
            .filter(|task| filters.iter().all(|filter| filter.matches(task)))
            .cloned()
            .collect::<Vec<_>>();
        tasks.sort_by(|a, b| {
            b.updated_at
                .cmp(&a.updated_at)
                .then_with(|| a.id.cmp(&b.id))
        });
        Ok(tasks)
    }
}
fn save(task: &FileTask, tasks: &Tasks, events: &Arc<dyn Events>) -> Result<()> {
    let mut registry = tasks.lock().map_err(|_| anyhow!("file task state poisoned"))?;
    if *task.deleted.borrow() {
        if registry.rows.remove(&task.id).is_some() {
            drop(registry);
            events.changed(task);
        }
        bail!("File task deleted");
    }
    registry.rows.insert(task.id.clone(), task.clone());
    drop(registry);
    events.changed(task);
    Ok(())
}
async fn run_job(
    mut task: FileTask,
    job: impl Future<Output = (Vec<String>, Result<()>)>,
    tasks: &Tasks,
    events: &Arc<dyn Events>,
) -> Result<FileTask> {
    task.status = FileTaskStatus::Running;
    task.updated_at = Utc::now();
    save(&task, tasks, events)?;
    let (paths, result) = job.await;
    task.completed_paths = paths;
    finish(task, result, tasks, events)
}

async fn execute(
    mut task: FileTask,
    work: Work,
    tasks: &Tasks,
    events: &Arc<dyn Events>,
    hooks: &Arc<dyn Hooks>,
) -> Result<FileTask> {
    let (ops, rename) = match work {
        Work::Download(state) => {
            let mut deleted = task.deleted.subscribe();
            let permit = tokio::select! {
                _ = deleted.wait_for(|value| *value) => bail!("File task deleted"),
                permit = state.archives.wait_for_slot() => permit,
            };
            let path = task.source_paths[0].clone();
            let id = task.id.clone();
            let archive = task.download.clone().expect("download task");
            let job = async move {
                use crate::features::services::files::archive_downloads::prepare_directory_task;
                match prepare_directory_task(&state, path.clone(), id, permit).await {
                    Ok(file) => {
                        archive.set(file).expect("new download task");
                        (vec![path], Ok(()))
                    }
                    Err(error) => (Vec::new(), Err(error)),
                }
            };
            return run_job(task, job, tasks, events).await;
        }
        Work::Job(job) => return run_job(task, job, tasks, events).await,
        Work::Transfer { ops, rename } => (ops, rename),
    };
    let result = async {
        hooks.authorize(task.kind, &ops).await?;
        let paths = task.source_paths.clone();
        let (bytes, items) = tokio::task::spawn_blocking(move || -> Result<(i64, i64)> {
            let mut bytes = 0_i64;
            let mut items = 0_i64;
            for path in paths {
                let (b, i) = plain_libs::filesystem::measure(Path::new(&path))?;
                bytes = bytes
                    .checked_add(b)
                    .ok_or_else(|| anyhow!("file size overflow"))?;
                items = items
                    .checked_add(i)
                    .ok_or_else(|| anyhow!("file count overflow"))?;
            }
            Ok((bytes, items))
        })
        .await??;
        task.total_bytes = bytes;
        task.total_items = items;
        task.status = FileTaskStatus::Running;
        task.updated_at = Utc::now();
        save(&task, tasks, events)?;
        for op in ops {
            if deleting() { break; }
            hooks
                .authorize(task.kind, std::slice::from_ref(&op))
                .await?;
            let prepared = hooks.prepare(task.kind, &op).await?;
            hooks
                .authorize(task.kind, std::slice::from_ref(&op))
                .await?;
            if deleting() { break; }
            let state = tasks.clone();
            let emitter = events.clone();
            let id = task.id.clone();
            let last_event = Mutex::new(std::time::Instant::now());
            let progress = move |bytes: i64, items: i64| -> std::io::Result<()> {
                let mut tasks = state
                    .lock()
                    .map_err(|_| std::io::Error::other("file task state poisoned"))?;
                let task = tasks
                    .rows.get_mut(&id)
                    .ok_or_else(|| std::io::Error::other("file task disappeared"))?;
                if bytes > 0 && items == 0 && *task.deleted.borrow() {
                    return Err(std::io::Error::other("File task deleted"));
                }
                task.done_bytes = task
                    .done_bytes
                    .checked_add(bytes)
                    .ok_or_else(|| std::io::Error::other("file size overflow"))?;
                task.done_items = task
                    .done_items
                    .checked_add(items)
                    .ok_or_else(|| std::io::Error::other("file count overflow"))?;
                task.updated_at = Utc::now();
                let mut last = last_event
                    .lock()
                    .map_err(|_| std::io::Error::other("file task event state poisoned"))?;
                if last.elapsed() >= std::time::Duration::from_millis(200) {
                    *last = std::time::Instant::now();
                    let snapshot = task.clone();
                    drop(tasks);
                    emitter.changed(&snapshot);
                }
                Ok(())
            };
            let src = Path::new(&op.src);
            let dst = Path::new(&op.dst);
            let (destination, renamed) = match task.kind {
                FileTaskType::Copy => (
                    plain_libs::filesystem::copy_path_with_progress(src, dst, op.overwrite, Some(&progress)).await?,
                    false,
                ),
                FileTaskType::Move => plain_libs::filesystem::transfer_move(
                    src, dst, op.overwrite, rename, Some(&progress),
                ).await?,
                _ => bail!("invalid transfer task"),
            };
            let completed = CompletedOp {
                src: op.src,
                dst: destination
                    .to_str()
                    .ok_or_else(|| anyhow!("invalid destination encoding"))?
                    .into(),
            };
            {
                let mut tasks = tasks
                    .lock()
                    .map_err(|_| anyhow!("file task state poisoned"))?;
                tasks
                    .rows.get_mut(&task.id)
                    .ok_or_else(|| anyhow!("file task disappeared"))?
                    .completed_ops
                    .push(completed.clone());
            }
            hooks
                .completed(task.kind, &completed, prepared, renamed && !op.overwrite)
                .await?;
        }
        Ok::<_, plain_libs::anyhow::Error>(())
    }
    .await;
    if let Ok(state) = tasks.lock() {
        if let Some(current) = state.rows.get(&task.id) {
            task = current.clone();
        }
    }
    let result = result.and_then(|()| {
        if task.done_bytes != task.total_bytes || task.done_items != task.total_items {
            bail!("source changed during file task");
        }
        Ok(())
    });
    finish(task, result, tasks, events)
}

fn finish(mut task: FileTask, result: Result<()>, tasks: &Tasks, events: &Arc<dyn Events>) -> Result<FileTask> {
    task.updated_at = Utc::now();
    if task.download.is_none() {
        task.source_paths.clear();
    }
    match result {
        Ok(()) => {
            task.status = FileTaskStatus::Done;
            task.error.clear();
        }
        Err(error) => {
            task.status = FileTaskStatus::Error;
            task.error = error.to_string();
        }
    }
    save(&task, tasks, events)?;
    Ok(task)
}
#[cfg(test)]
#[path = "../../../../tests/plain-rs/unit/features/files/tasks.rs"]
mod tests;
