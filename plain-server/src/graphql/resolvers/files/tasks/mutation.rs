use super::super::restricted;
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
        dst_dir: String,
        #[graphql(default)] overwrite: bool,
        dst_peer_id: Option<ID>,
    ) -> Result<FileTaskResult> {
        transfer(ctx, FileTaskType::Copy, src, dst_dir, overwrite, dst_peer_id).await
    }

    async fn move_files(
        &self,
        ctx: &Context<'_>,
        src: Vec<String>,
        dst_dir: String,
        #[graphql(default)] overwrite: bool,
        dst_peer_id: Option<ID>,
    ) -> Result<FileTaskResult> {
        transfer(ctx, FileTaskType::Move, src, dst_dir, overwrite, dst_peer_id).await
    }

    async fn trash_files(&self, ctx: &Context<'_>, paths: Vec<String>) -> Result<FileTaskResult> {
        selection(ctx, FileTaskType::Trash, paths).await
    }

    async fn delete_files(&self, ctx: &Context<'_>, paths: Vec<String>) -> Result<FileTaskResult> {
        selection(ctx, FileTaskType::Delete, paths).await
    }

    async fn delete_file_tasks(&self, ctx: &Context<'_>, query: String) -> Result<Option<bool>> {
        let (client, tasks) = context(ctx)?;
        Ok(Some(tasks.delete_tasks(&client, &query)?))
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
        if target == plain_rs::features::services::files::archives::TASK_DOWNLOAD_TARGET {
            let [path]: [String; 1] = paths.try_into()
                .map_err(|_| plain_graphql::Error::new("Directory download requires one path"))?;
            return Ok(tasks.prepare_directory_download(state, &client, path)?.into());
        }
        if let Some(files) = restricted(ctx, paths.iter().map(String::as_str).chain([target.as_str()])).await? {
            return Ok(tasks.enqueue(&client, FileTaskType::CreateZip, paths.clone(), async move {
                let result = files.archive(&state, paths.clone(), target, true).await;
                (if result.is_ok() { paths } else { Vec::new() }, result)
            })?.into());
        }
        Ok(tasks
            .enqueue(&client, FileTaskType::CreateZip, paths.clone(), async move {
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
            })?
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
        let paths = vec![path.clone()];
        if let Some(files) = restricted(ctx, paths.iter().map(String::as_str).chain([target.as_str()])).await? {
            return Ok(tasks.enqueue(&client, FileTaskType::ExtractZip, paths.clone(), async move {
                let result = files.archive(&state, paths.clone(), target, false).await;
                (if result.is_ok() { paths } else { Vec::new() }, result)
            })?.into());
        }
        Ok(tasks
            .enqueue(&client, FileTaskType::ExtractZip, vec![path.clone()], async move {
                let result = archive_operations::unpack(
                    &state.file_platform,
                    path.clone(),
                    target,
                    state.stop.clone(),
                )
                .await
                .map(|_| ())
                .map_err(plain_libs::anyhow::Error::msg);
                (if result.is_ok() { vec![path] } else { Vec::new() }, result)
            })?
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
    dst_dir: String,
    overwrite: bool,
    dst_peer_id: Option<ID>,
) -> Result<FileTaskResult> {
    let (client, tasks) = context(ctx)?;
    if let Some(peer) = dst_peer_id {
        let state = ctx.data::<crate::server::ServerState>()?.clone();
        return Ok(crate::managed_peers::transfer::enqueue(state, &client, kind, src, dst_dir, overwrite, peer.0)?.into());
    }
    if let Some(files) = restricted(ctx, src.iter().map(String::as_str).chain([dst_dir.as_str()])).await? {
        let worker = tasks.clone();
        return Ok(tasks.enqueue(&client, kind, src.clone(), async move {
            let mut done = Vec::new();
            let result = files.transfer(&worker, kind, src, &dst_dir, overwrite, &mut done).await;
            (done, result)
        })?.into());
    }
    let platform =
        ctx.data::<Arc<plain_rs::features::services::files::platform::FilePlatform>>()?;
    platform.authorize(&dst_dir, true).await?;
    if !tokio::fs::metadata(&dst_dir)
        .await
        .is_ok_and(|entry| entry.is_dir())
    {
        return Err(plain_graphql::Error::new("Destination must be a directory"));
    }
    let ops = src
        .into_iter()
        .map(|src| FileTaskOp {
            src,
            dst: dst_dir.clone(),
            overwrite,
        })
        .collect();
    Ok(tasks.create(&client, kind, ops).await?.task.into())
}

async fn selection(
    ctx: &Context<'_>,
    kind: FileTaskType,
    paths: Vec<String>,
) -> Result<FileTaskResult> {
    let (client, tasks) = context(ctx)?;
    let files = restricted(ctx, paths.iter().map(String::as_str)).await?;
    Ok(tasks
        .enqueue(&client, kind, paths.clone(), {
            let tasks = tasks.clone();
            async move {
                let mut done = Vec::new();
                let result = match (kind, files) {
                    (FileTaskType::Delete, Some(files)) => files.delete(paths, &mut done).await,
                    (FileTaskType::Trash, _) => tasks.trash_selection(paths, &mut done).await,
                    (FileTaskType::Delete, _) => tasks.delete_selected(paths, &mut done).await,
                    (FileTaskType::Restore, _) => tasks.restore_paths(paths, &mut done).await,
                    _ => unreachable!("not a selection task"),
                };
                (done, result.map(|_| ()))
            }
        })?
        .into())
}
