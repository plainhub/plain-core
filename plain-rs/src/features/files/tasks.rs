use crate::features::access_error::AccessErrorCode;
use plain_libs::anyhow::{Result, anyhow, bail};
use plain_libs::chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::{
    collections::HashMap,
    future::Future,
    path::Path,
    pin::Pin,
    sync::{Arc, Mutex},
};
use tokio::sync::{mpsc, oneshot};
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
    pub completed_paths: Vec<String>,
}
impl FileTask {
    fn new(client_id: &str, kind: FileTaskType) -> Result<Self> {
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
            completed_paths: Vec::new(),
        })
    }
}
pub trait Events: Send + Sync + 'static {
    fn changed(&self, task: &FileTask);
}
pub type HookResult<'a> = Pin<Box<dyn Future<Output = Result<()>> + Send + 'a>>;
pub type PrepareResult<'a> =
    Pin<Box<dyn Future<Output = Result<plain_libs::serde_json::Value>> + Send + 'a>>;
pub trait Hooks: Send + Sync + 'static {
    fn prepare<'a>(&'a self, _: FileTaskType, _: &'a FileTaskOp) -> PrepareResult<'a> {
        Box::pin(async { Ok(plain_libs::serde_json::Value::Null) })
    }
    fn completed_with_snapshot<'a>(
        &'a self,
        kind: FileTaskType,
        op: &'a CompletedOp,
        _: &'a plain_libs::serde_json::Value,
    ) -> HookResult<'a> {
        self.completed(kind, op)
    }
    fn authorize<'a>(&'a self, kind: FileTaskType, ops: &'a [FileTaskOp]) -> HookResult<'a>;
    fn completed<'a>(&'a self, kind: FileTaskType, op: &'a CompletedOp) -> HookResult<'a>;
}
struct NoHooks;
impl Hooks for NoHooks {
    fn authorize<'a>(&'a self, _: FileTaskType, _: &'a [FileTaskOp]) -> HookResult<'a> {
        Box::pin(async { Ok(()) })
    }
    fn completed<'a>(&'a self, _: FileTaskType, _: &'a CompletedOp) -> HookResult<'a> {
        Box::pin(async { Ok(()) })
    }
}
type Job = Pin<Box<dyn Future<Output = (Vec<String>, Result<()>)> + Send>>;
enum Work {
    Transfer { ops: Vec<FileTaskOp>, rename: bool },
    Job(Job),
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
type Tasks = Arc<Mutex<HashMap<String, FileTask>>>;
pub struct Service {
    queue: mpsc::Sender<Request>,
    tasks: Tasks,
    events: Arc<dyn Events>,
}
impl Service {
    pub fn new(events: Arc<dyn Events>) -> Self {
        Self::with_hooks(events, Arc::new(NoHooks))
    }
    pub fn with_hooks(events: Arc<dyn Events>, hooks: Arc<dyn Hooks>) -> Self {
        let (queue, mut receiver) = mpsc::channel::<Request>(32);
        let tasks = Tasks::default();
        let state = tasks.clone();
        let emitter = events.clone();
        tokio::spawn(async move {
            while let Some(request) = receiver.recv().await {
                let Request { task, work, completion } = request;
                let result = execute(task, work, &state, &emitter, &hooks).await;
                let _ = completion.send(result);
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
        self.admit(client_id, kind, Work::Transfer { ops, rename: false })
    }
    pub fn rename(&self, client_id: &str, src: String, dst: String) -> Result<TaskRun> {
        self.admit(
            client_id,
            FileTaskType::Move,
            Work::Transfer {
                ops: vec![FileTaskOp {
                    src,
                    dst,
                    overwrite: false,
                }],
                rename: true,
            },
        )
    }
    pub fn enqueue(
        &self,
        client_id: &str,
        kind: FileTaskType,
        job: impl Future<Output = (Vec<String>, Result<()>)> + Send + 'static,
    ) -> Result<TaskRun> {
        self.admit(client_id, kind, Work::Job(Box::pin(job)))
    }

    pub(crate) async fn run_media(
        self: &Arc<Self>,
        client_id: &str,
        kind: FileTaskType,
        job: impl Future<Output = (Vec<String>, Result<()>)> + Send + 'static,
    ) -> Result<FileTask> {
        let task = FileTask::new(client_id, kind)?;
        let service = self.clone();
        tokio::spawn(async move {
            run_job(task, job, &service.tasks, &service.events).await
        }).await?
    }

    fn admit(&self, client_id: &str, kind: FileTaskType, work: Work) -> Result<TaskRun> {
        let task = FileTask::new(client_id, kind)?;
        let permit = self
            .queue
            .try_reserve()
            .map_err(|e| anyhow!("file task queue: {e}"))?;
        save(&task, &self.tasks, &self.events)?;
        let (completion, receipt) = oneshot::channel();
        permit.send(Request { task: task.clone(), work, completion });
        Ok(TaskRun { task, completion: receipt })
    }
    #[cfg(test)]
    fn get(&self, id: &str) -> Result<Option<FileTask>> {
        Ok(self
            .tasks
            .lock()
            .map_err(|_| anyhow!("file task state poisoned"))?
            .get(id)
            .cloned())
    }
    pub fn delete_finished(&self, client_id: &str, query: &str) -> Result<bool> {
        if client_id.is_empty() {
            bail!(AccessErrorCode::Unauthorized);
        }
        let filters = TaskFilter::parse(query)?;
        if filters.is_empty() {
            bail!("query is required to delete file tasks");
        }
        let mut tasks = self.tasks.lock().map_err(|_| anyhow!("file task state poisoned"))?;
        let count = tasks.len();
        tasks.retain(|_, task| !(task.client_id == client_id
            && matches!(task.status, FileTaskStatus::Done | FileTaskStatus::Error)
            && filters.iter().all(|filter| filter.matches(task))));
        Ok(tasks.len() < count)
    }
    pub fn list(&self, client_id: &str, query: &str) -> Result<Vec<FileTask>> {
        if client_id.is_empty() {
            bail!(AccessErrorCode::Unauthorized);
        }
        let filters = TaskFilter::parse(query)?;
        let mut tasks = self.tasks.lock().map_err(|_| anyhow!("file task state poisoned"))?
            .values()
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
    tasks
        .lock()
        .map_err(|_| anyhow!("file task state poisoned"))?
        .insert(task.id.clone(), task.clone());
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
        Work::Job(job) => return run_job(task, job, tasks, events).await,
        Work::Transfer { ops, rename } => (ops, rename),
    };
    let result = async {
        hooks.authorize(task.kind, &ops).await?;
        let paths = ops.iter().map(|op| op.src.clone()).collect::<Vec<_>>();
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
            hooks
                .authorize(task.kind, std::slice::from_ref(&op))
                .await?;
            let prepared = hooks.prepare(task.kind, &op).await?;
            hooks
                .authorize(task.kind, std::slice::from_ref(&op))
                .await?;
            let state = tasks.clone();
            let emitter = events.clone();
            let id = task.id.clone();
            let last_event = Mutex::new(std::time::Instant::now());
            let progress = move |bytes: i64, items: i64| -> std::io::Result<()> {
                let mut tasks = state
                    .lock()
                    .map_err(|_| std::io::Error::other("file task state poisoned"))?;
                let task = tasks
                    .get_mut(&id)
                    .ok_or_else(|| std::io::Error::other("file task disappeared"))?;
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
            let destination = if rename {
                plain_libs::filesystem::rename_with_progress(
                    Path::new(&op.src),
                    Path::new(&op.dst),
                    Some(&progress),
                )
                .await?;
                Path::new(&op.dst).to_owned()
            } else {
                match task.kind {
                    FileTaskType::Copy => {
                        plain_libs::filesystem::copy_path_with_progress(
                            Path::new(&op.src),
                            Path::new(&op.dst),
                            op.overwrite,
                            Some(&progress),
                        )
                        .await?
                    }
                    FileTaskType::Move => {
                        plain_libs::filesystem::move_path_with_progress(
                            Path::new(&op.src),
                            Path::new(&op.dst),
                            op.overwrite,
                            Some(&progress),
                        )
                        .await?
                    }
                    _ => bail!("invalid transfer task"),
                }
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
                    .get_mut(&task.id)
                    .ok_or_else(|| anyhow!("file task disappeared"))?
                    .completed_ops
                    .push(completed.clone());
            }
            hooks
                .completed_with_snapshot(task.kind, &completed, &prepared)
                .await?;
        }
        Ok::<_, plain_libs::anyhow::Error>(())
    }
    .await;
    if let Ok(state) = tasks.lock() {
        if let Some(current) = state.get(&task.id) {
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
