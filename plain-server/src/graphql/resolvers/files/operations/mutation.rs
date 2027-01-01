//! Public `/graphql` roots that write: file operations, media-library
//! actions and the resumable-upload merge state.
//!
use super::super::restricted;
use super::{MergeTask, STORAGE, merge_task, prefs};
use crate::graphql::resolvers::files::types::{File, VolumeBookmark};
use crate::graphql::resolvers::media::query::MediaDataType;
use crate::graphql::types::ActionResult;
use crate::http::auth::public_gate;
use plain_graphql::{Context, ID, Object};
use plain_libs::serde_json::{Value, json};
use plain_libs::utils::base64::base64_decode_checked;
use plain_rs::features::access_error::AccessErrorCode;
use plain_rs::features::services::files::provider_query as provider_plan;
use plain_rs::features::services::files::provider_query::Provider;
use plain_rs::infrastructure::db::Db;
use plain_rs::infrastructure::events::WsEvent;
use std::sync::Arc;
use tokio::sync::broadcast::Sender;

async fn write_file(
    ctx: &Context<'_>,
    operation: plain_libs::filesystem::writes::Operation,
) -> plain_graphql::Result<File> {
    if let Some(files) = restricted(ctx, [operation.path()]).await? {
        return Ok(files.write(operation).await?.into());
    }
    let platform = ctx.data::<Arc<plain_rs::features::services::files::platform::FilePlatform>>()?;
    Ok(plain_rs::features::services::files::writes::execute(platform, operation)
        .await.map_err(plain_graphql::Error::new)?.into())
}

#[derive(Default)]
pub struct FileOpsMutation;

#[Object]
impl FileOpsMutation {
    /// Save a local folder access bookmark or refresh it by volume ID.
    #[graphql(guard = "crate::http::auth::public_gate::LocalOwner")]
    fn save_volume_bookmark(
        &self,
        ctx: &Context<'_>,
        id: Option<ID>,
        path: String,
        bookmark: String,
    ) -> plain_graphql::Result<VolumeBookmark> {
        let bookmark = base64_decode_checked(&bookmark)?;
        let events = ctx.data::<Sender<WsEvent>>()?;
        let saved = ctx.data::<Arc<Db>>()?.save_volume_bookmark(
            id.as_ref().map(|id| id.as_str()),
            &path,
            &bookmark,
        )?;
        let _ = events.send(WsEvent::volume_changed());
        Ok(saved.into())
    }

    /// Remove a local folder access bookmark.
    #[graphql(guard = "crate::http::auth::public_gate::LocalOwner")]
    fn delete_volume_bookmark(&self, ctx: &Context<'_>, id: ID) -> plain_graphql::Result<bool> {
        let events = ctx.data::<Sender<WsEvent>>()?;
        let removed = ctx.data::<Arc<Db>>()?.delete_volume_bookmark(id.as_str())?;
        if removed {
            let _ = events.send(WsEvent::volume_changed());
        }
        Ok(removed)
    }

    async fn create_file(&self, ctx: &Context<'_>, path: String) -> plain_graphql::Result<File> {
        public_gate::require(ctx, prefs(ctx), &[STORAGE])?;
        write_file(ctx, plain_libs::filesystem::writes::Operation::CreateFile { path }).await
    }
    async fn cache_zip_entry(
        &self,
        ctx: &Context<'_>,
        path: String,
    ) -> plain_graphql::Result<String> {
        public_gate::require(ctx, prefs(ctx), &[STORAGE])?;
        let services = ctx.data::<plain_rs::runtime::Runtime>()?;
        if let Some(files) = restricted(ctx, [path.as_str()]).await? {
            return Ok(files.preview(services, path).await?.to_string_lossy().into_owned());
        }
        let path = services
            .archives
            .preview(&services.file_platform, path)
            .await
            .map_err(plain_graphql::Error::new)?;
        Ok(path.to_string_lossy().into_owned())
    }

    async fn create_dir(&self, ctx: &Context<'_>, path: String) -> plain_graphql::Result<File> {
        public_gate::require(ctx, prefs(ctx), &[STORAGE])?;
        write_file(ctx, plain_libs::filesystem::writes::Operation::CreateDirectory { path }).await
    }

    async fn rename_file(
        &self,
        ctx: &Context<'_>,
        path: String,
        name: String,
    ) -> plain_graphql::Result<Option<String>> {
        public_gate::require(ctx, prefs(ctx), &[STORAGE])?;
        if let Some(files) = restricted(ctx, [path.as_str()]).await? {
            return Ok(Some(files.rename(&path, &name).await?));
        }
        Ok(ctx
            .data::<Arc<plain_rs::features::services::files::file_tasks::FileTasks>>()?
            .rename(&super::super::tasks::caller(ctx)?, path, name)
            .await?)
    }

    async fn write_text_file(
        &self,
        ctx: &Context<'_>,
        path: String,
        content: String,
        overwrite: bool,
    ) -> plain_graphql::Result<File> {
        public_gate::require(ctx, prefs(ctx), &[STORAGE])?;
        write_file(ctx,
            plain_libs::filesystem::writes::Operation::WriteText {
                path,
                content,
                overwrite,
            },
        ).await
    }

    async fn copy_file_to_directory(
        &self,
        ctx: &Context<'_>,
        src: String,
        directory: String,
        name: String,
    ) -> plain_graphql::Result<String> {
        public_gate::require(ctx, prefs(ctx), &[STORAGE])?;
        if (src.starts_with("content://") || src.starts_with("ph://"))
            && !public_gate::is_local(ctx)
        {
            return Err(plain_graphql::Error::from(AccessErrorCode::NoPermission));
        }
        if let Some(files) = restricted(ctx, [src.as_str(), directory.as_str()]).await? {
            let dst = plain_rs::features::services::files::file_tasks::named_directory(&directory, &name)?.join(name);
            let path = dst.to_string_lossy().into_owned();
            files.copy(&src, &path, false).await?;
            return Ok(path);
        }
        Ok(plain_rs::features::services::files::named_copy::copy(
            ctx.data::<crate::server::ServerState>()?,
            super::super::tasks::caller(ctx)?,
            src,
            directory,
            name,
        )
        .await?)
    }

    async fn delete_chunks(
        &self,
        ctx: &Context<'_>,
        file_id: String,
    ) -> plain_graphql::Result<bool> {
        public_gate::require(ctx, prefs(ctx), &[STORAGE])?;
        let base = upload_base(ctx).await?;
        ctx.data_unchecked::<std::sync::Arc<plain_rs::features::files::uploads::Runtime>>()
            .delete(&base, &file_id)
            .await
            .map_err(|error| plain_graphql::Error::from(error))
    }

    /// Starts the merge and returns immediately; completion arrives over the
    /// websocket, and `mergeStatus` is the polling fallback for a lost event.
    async fn merge_chunks(
        &self,
        ctx: &Context<'_>,
        file_id: String,
        total_chunks: i32,
        path: String,
        replace: bool,
        total_size: plain_rs::infrastructure::types::Long,
    ) -> plain_graphql::Result<MergeTask> {
        public_gate::require(ctx, prefs(ctx), &[STORAGE])?;
        let platform =
            ctx.data::<Arc<plain_rs::features::services::files::platform::FilePlatform>>()?;
        let path = platform.resolve_reference(&path)?;
        let kind = if let Some(files) = restricted(ctx, [path.as_str()]).await? {
            plain_rs::features::files::uploads::Kind::Resource {
                name: path.rsplit('/').next().unwrap_or_default().to_owned(),
                write: Arc::new(move |source| {
                    let files = files.clone();
                    let path = path.clone();
                    Box::pin(async move { files.copy(&source.to_string_lossy(), &path, replace).await })
                }),
            }
        } else if path.starts_with("content://") {
            if !replace {
                return Err("Resource upload requires replacement".into());
            }
            let host = ctx
                .data::<Arc<plain_rs::infrastructure::host::bridge::Host>>()?
                .clone();
            let destination = path.clone();
            plain_rs::features::files::uploads::Kind::Resource {
                name: path.rsplit('/').next().unwrap_or_default().to_owned(),
                write: Arc::new(move |source| {
                    let host = host.clone();
                    let destination = destination.clone();
                    Box::pin(async move {
                        plain_rs::features::services::files::resources::write(
                            &host,
                            &source,
                            &destination,
                        )
                        .await
                        .map_err(plain_libs::anyhow::Error::msg)
                    })
                }),
            }
        } else {
            if path.contains("://") {
                return Err("Unsupported upload destination".into());
            }
            platform.authorize(&path, true).await?;
            plain_rs::features::files::uploads::Kind::File {
                path: path.into(),
                replace,
            }
        };
        start_merge(ctx, file_id, total_chunks, total_size.0, kind).await
    }

    async fn merge_app_file_chunks(
        &self,
        ctx: &Context<'_>,
        file_id: String,
        total_chunks: i32,
        file_name: String,
        total_size: plain_rs::infrastructure::types::Long,
    ) -> plain_graphql::Result<MergeTask> {
        public_gate::require(ctx, prefs(ctx), &[STORAGE])?;
        start_merge(
            ctx,
            file_id,
            total_chunks,
            total_size.0,
            plain_rs::features::files::uploads::Kind::AppFile { name: file_name },
        )
        .await
    }
}

#[derive(plain_graphql::SimpleObject)]
pub struct DeleteReceipt {
    affected_count: i32,
    confirmation_id: Option<String>,
}

#[derive(plain_graphql::SimpleObject)]
pub struct MovedMedia {
    source_id: ID,
    id: ID,
    path: String,
}

#[derive(plain_graphql::SimpleObject)]
pub struct MediaMoveResult {
    affected_count: i32,
    moved: Vec<MovedMedia>,
}

#[derive(Default)]
pub struct MediaItemsMutation;

#[Object]
impl MediaItemsMutation {
    /// Deletes only items in the media Trash. System photos require confirmation on the iPhone.
    /// A blank query would match the whole library, and a bulk delete is
    /// not something a client should be able to aim at everything by
    /// accident — it is refused before the platform is asked.
    async fn delete_media_items(
        &self,
        ctx: &Context<'_>,
        r#type: MediaDataType,
        query: String,
    ) -> plain_graphql::Result<DeleteReceipt> {
        require_explicit_query(&query)?;
        require_narrowing_media(ctx, r#type, &query).await?;
        let receipt = media_action(ctx, "delete", r#type, &query, Value::Null).await?;
        Ok(DeleteReceipt {
            affected_count: receipt.affected_count,
            confirmation_id: receipt.confirmation_id,
        })
    }

    async fn trash_media_items(
        &self,
        ctx: &Context<'_>,
        r#type: MediaDataType,
        query: String,
    ) -> plain_graphql::Result<ActionResult> {
        require_explicit_query(&query)?;
        require_narrowing_media(ctx, r#type, &query).await?;
        let affected = media_action(ctx, "trash", r#type, &query, Value::Null).await?;
        Ok(ActionResult {
            affected_count: affected.affected_count,
        })
    }

    async fn restore_media_items(
        &self,
        ctx: &Context<'_>,
        r#type: MediaDataType,
        query: String,
    ) -> plain_graphql::Result<ActionResult> {
        require_explicit_query(&query)?;
        require_narrowing_media(ctx, r#type, &query).await?;
        let affected = media_action(ctx, "restore", r#type, &query, Value::Null).await?;
        Ok(ActionResult {
            affected_count: affected.affected_count,
        })
    }

    async fn move_media_items(
        &self,
        ctx: &Context<'_>,
        r#type: MediaDataType,
        query: String,
        dest_dir: String,
    ) -> plain_graphql::Result<MediaMoveResult> {
        public_gate::require(ctx, prefs(ctx), &[STORAGE])?;
        require_explicit_query(&query)?;
        require_narrowing_media(ctx, r#type, &query).await?;
        let receipt = media_action(ctx, "move", r#type, &query, json!(dest_dir)).await?;
        Ok(MediaMoveResult {
            affected_count: receipt.affected_count,
            moved: receipt.moved.into_iter().map(|item| MovedMedia {
                id: item.destination_id.unwrap_or_else(|| item.id.clone()).into(),
                source_id: item.id.into(),
                path: item.destination_path,
            }).collect(),
        })
    }
}

fn require_explicit_query(query: &str) -> plain_graphql::Result<()> {
    if query.trim().is_empty() {
        return Err(plain_graphql::Error::new("explicit query required"));
    }
    Ok(())
}

/// Refuses a media action whose query builds no clause, which would resolve to
/// every row of the library. Blank is already the caller's business; this is
/// the other half — a query can be non-empty and still name nothing that
/// narrows, because the fields it carries are ones this provider does not act
/// on.
async fn require_narrowing_media(
    ctx: &Context<'_>,
    r#type: MediaDataType,
    query: &str,
) -> plain_graphql::Result<()> {
    let provider = match r#type {
        MediaDataType::AUDIO => Provider::Audio,
        MediaDataType::VIDEO => Provider::Video,
        MediaDataType::IMAGE => Provider::Image,
        MediaDataType::DOC => Provider::Doc,
    };
    provider_plan::require_narrowing(ctx.data_unchecked::<Arc<Db>>(), provider, query)
        .map_err(|error| plain_graphql::Error::from(error))
}

async fn media_action(
    ctx: &Context<'_>,
    action: &str,
    r#type: MediaDataType,
    query: &str,
    dest: Value,
) -> plain_graphql::Result<plain_rs::features::services::files::media_actions::MediaActionReceipt> {
    public_gate::require(
        ctx,
        prefs(ctx),
        &[crate::graphql::resolvers::media::query::access_feature(
            r#type.data_type(),
        )],
    )?;
    use plain_rs::features::media::actions::Action;
    let action = match action {
        "delete" => Action::Delete,
        "trash" => Action::Trash,
        "restore" => Action::Restore,
        "move" => Action::Move,
        _ => return Err("invalid media action".into()),
    };
    let data_type = match r#type {
        MediaDataType::AUDIO => plain_rs::features::enums::DataType::Audio,
        MediaDataType::VIDEO => plain_rs::features::enums::DataType::Video,
        MediaDataType::IMAGE => plain_rs::features::enums::DataType::Image,
        MediaDataType::DOC => plain_rs::features::enums::DataType::Doc,
    };
    #[cfg(target_os = "ios")]
    crate::graphql::resolvers::media::query::catalog(ctx, data_type).await?;
    let local = public_gate::is_local(ctx);
    let browser = if !local
        && action == Action::Delete
        && let Some(client) = ctx.data_opt::<crate::graphql::executor::RequestClient>()
    {
        ctx.data::<Arc<Db>>()?
            .session_get(client.client_id())?
            .filter(|session| session.r#type == plain_rs::features::sessions::SessionType::Login)
            .map(|session| session.client_id)
    } else {
        None
    };
    ctx.data::<Arc<plain_rs::features::services::files::file_tasks::FileTasks>>()?
        .run_media_query(
            ctx.data::<String>()?,
            data_type,
            action,
            query,
            dest.as_str().unwrap_or_default(),
            local,
            browser,
        )
        .await
        .map_err(Into::into)
}

async fn upload_base(ctx: &Context<'_>) -> plain_graphql::Result<std::path::PathBuf> {
    Ok(ctx
        .data::<Arc<plain_rs::features::services::files::upload_chunks::UploadChunks>>()?
        .directory()
        .to_path_buf())
}

async fn start_merge(
    ctx: &Context<'_>,
    id: String,
    count: i32,
    size: i64,
    kind: plain_rs::features::files::uploads::Kind,
) -> plain_graphql::Result<MergeTask> {
    let base = upload_base(ctx).await?;
    let store = ctx
        .data_unchecked::<std::sync::Arc<plain_rs::features::files::app_files::FileStore>>()
        .clone();
    let runtime = ctx
        .data_unchecked::<std::sync::Arc<plain_rs::features::files::uploads::Runtime>>()
        .clone();
    let events = ctx
        .data_unchecked::<tokio::sync::broadcast::Sender<plain_rs::infrastructure::events::WsEvent>>()
        .clone();
    let value = runtime
        .start(store, base, id, count, size, kind, events)
        .await
        .map_err(|error| plain_graphql::Error::from(error))?;
    Ok(merge_task(&value))
}
