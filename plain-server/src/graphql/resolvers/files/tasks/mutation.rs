use super::{FileTaskResult, caller};
use plain_graphql::{Context, ID, Object, Result};
use plain_rs::features::access::AccessFeature;
use plain_rs::features::files::tasks::{FileTaskOp, FileTaskType};
use plain_rs::features::services::files::{archive_operations, file_tasks::FileTasks};
use std::sync::Arc;

#[derive(Default)]
pub struct FileTaskMutation;

#[Object]
impl FileTaskMutation {
    async fn copy_files(
        &self,
        ctx: &Context<'_>,
        src: Vec<String>,
        dst: String,
        #[graphql(default)] overwrite: bool,
    ) -> Result<FileTaskResult> {
        transfer(ctx, FileTaskType::Copy, src, dst, overwrite).await
    }

    async fn move_files(
        &self,
        ctx: &Context<'_>,
        src: Vec<String>,
        dst: String,
        #[graphql(default)] overwrite: bool,
    ) -> Result<FileTaskResult> {
        transfer(ctx, FileTaskType::Move, src, dst, overwrite).await
    }

    async fn trash_files(&self, ctx: &Context<'_>, paths: Vec<String>) -> Result<FileTaskResult> {
        selection(ctx, FileTaskType::Trash, paths).await
    }

    async fn delete_files(&self, ctx: &Context<'_>, paths: Vec<String>) -> Result<FileTaskResult> {
        selection(ctx, FileTaskType::Delete, paths).await
    }

    async fn delete_file_tasks(&self, ctx: &Context<'_>, ids: Vec<ID>) -> Result<Option<bool>> {
        let (client, tasks) = context(ctx)?;
        Ok(Some(tasks.delete_finished(&client, ids.into_iter().map(|id| id.0).collect())?))
    }

    async fn restore_files(&self, ctx: &Context<'_>, paths: Vec<String>) -> Result<FileTaskResult> {
        selection(ctx, FileTaskType::Restore, paths).await
    }

    async fn create_zip(
        &self,
        ctx: &Context<'_>,
        paths: Vec<String>,
        target: String,
    ) -> Result<FileTaskResult> {
        let (client, tasks) = context(ctx)?;
        let state = ctx.data::<plain_rs::runtime::Runtime>()?.clone();
        Ok(tasks
            .run(&client, FileTaskType::CreateZip, async move {
                let result = archive_operations::pack(
                    &state.file_platform,
                    paths.clone(),
                    target,
                    state.stop.clone(),
                )
                .await
                .map(|_| ())
                .map_err(plain_libs::anyhow::Error::msg);
                (if result.is_ok() { paths } else { Vec::new() }, result)
            })
            .await?
            .into())
    }

    async fn extract_zip(
        &self,
        ctx: &Context<'_>,
        path: String,
        target: String,
    ) -> Result<FileTaskResult> {
        let (client, tasks) = context(ctx)?;
        let state = ctx.data::<plain_rs::runtime::Runtime>()?.clone();
        Ok(tasks
            .run(&client, FileTaskType::ExtractZip, async move {
                let result = archive_operations::unpack(
                    &state.file_platform,
                    path.clone(),
                    target,
                    state.stop.clone(),
                )
                .await
                .map(|_| ())
                .map_err(plain_libs::anyhow::Error::msg);
                (
                    if result.is_ok() {
                        vec![path]
                    } else {
                        Vec::new()
                    },
                    result,
                )
            })
            .await?
            .into())
    }
}

fn context(ctx: &Context<'_>) -> Result<(String, Arc<FileTasks>)> {
    crate::http::auth::public_gate::require(
        ctx,
        ctx.data::<Arc<plain_rs::features::prefs::Prefs>>()?,
        &[AccessFeature::Files],
    )?;
    Ok((caller(ctx)?, ctx.data::<Arc<FileTasks>>()?.clone()))
}

async fn transfer(
    ctx: &Context<'_>,
    kind: FileTaskType,
    src: Vec<String>,
    dst: String,
    overwrite: bool,
) -> Result<FileTaskResult> {
    let (client, tasks) = context(ctx)?;
    let platform =
        ctx.data::<Arc<plain_rs::features::services::files::platform::FilePlatform>>()?;
    platform.authorize(&dst, true).await?;
    if !tokio::fs::metadata(&dst)
        .await
        .is_ok_and(|entry| entry.is_dir())
    {
        return Err(plain_graphql::Error::new("Destination must be a directory"));
    }
    let ops = src
        .into_iter()
        .map(|src| FileTaskOp {
            src,
            dst: dst.clone(),
            overwrite,
        })
        .collect();
    Ok(tasks.execute(&client, kind, ops).await?.into())
}

async fn selection(
    ctx: &Context<'_>,
    kind: FileTaskType,
    paths: Vec<String>,
) -> Result<FileTaskResult> {
    let (client, tasks) = context(ctx)?;
    Ok(tasks
        .run(&client, kind, {
            let tasks = tasks.clone();
            async move {
                let mut done = Vec::new();
                let result = match kind {
                    FileTaskType::Trash => tasks.trash_selection(paths, &mut done).await,
                    FileTaskType::Delete => tasks.delete_selected(paths, &mut done).await,
                    FileTaskType::Restore => tasks.restore_paths(paths, &mut done).await,
                    _ => unreachable!("not a selection task"),
                };
                (done, result.map(|_| ()))
            }
        })
        .await?
        .into())
}
