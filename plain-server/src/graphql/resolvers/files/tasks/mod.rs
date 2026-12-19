pub mod mutation;
pub mod query;

use plain_graphql::{Context, ID, Result, SimpleObject};
use plain_rs::features::access_error::AccessErrorCode;
use plain_rs::features::files::tasks::{FileTask, FileTaskStatus, FileTaskType};
use plain_rs::infrastructure::types::Instant;

#[derive(SimpleObject)]
#[graphql(name = "FileTask")]
pub(crate) struct FileTaskResult {
    id: ID,
    r#type: FileTaskType,
    status: FileTaskStatus,
    error: String,
    source_paths: Vec<String>,
    completed_paths: Vec<String>,
    created_at: Instant,
}

impl From<FileTask> for FileTaskResult {
    fn from(t: FileTask) -> Self {
        Self {
            id: ID(t.id),
            r#type: t.kind,
            status: t.status,
            error: t.error,
            source_paths: t.source_paths,
            completed_paths: t
                .completed_paths
                .into_iter()
                .chain(t.completed_ops.into_iter().map(|op| op.src))
                .collect(),
            created_at: Instant(t.created_at),
        }
    }
}

pub(super) fn caller(ctx: &Context<'_>) -> Result<String> {
    let client_id = ctx.data::<String>()?;
    if client_id.is_empty() {
        return Err(AccessErrorCode::Unauthorized.into());
    }
    Ok(client_id.clone())
}
