use super::{Share, state};
use crate::server::ServerState;
use plain_rs::infrastructure::events::{SHARES_CHANGED, WsEvent};
use plain_graphql::{Context, ID, InputObject, Object};
use plain_rs::features::files::shares;
use plain_rs::features::files::shares::{Service, SharePath};
use plain_rs::infrastructure::types::Instant;

#[derive(InputObject)]
struct SharePathInput {
    virtual_path: String,
    real_path: String,
    is_dir: bool,
}

#[derive(InputObject)]
struct ShareInput {
    name: String,
    password: String,
    expires_at: Option<Instant>,
    read_only: bool,
    data: Vec<SharePathInput>,
}

impl From<ShareInput> for shares::Input {
    fn from(input: ShareInput) -> Self {
        Self {
            name: input.name,
            password: input.password,
            expires_at: input.expires_at.map(|date| date.wire()),
            read_only: input.read_only,
            data: input
                .data
                .into_iter()
                .map(|path| SharePath {
                    virtual_path: path.virtual_path,
                    real_path: path.real_path,
                    is_dir: path.is_dir,
                })
                .collect(),
        }
    }
}

#[derive(Default)]
pub struct ShareHostMutation;

#[Object]
impl ShareHostMutation {
    async fn create_share(
        &self,
        ctx: &Context<'_>,
        input: ShareInput,
    ) -> plain_graphql::Result<Share> {
        save(ctx, None, input).await
    }
    async fn update_share(
        &self,
        ctx: &Context<'_>,
        id: ID,
        input: ShareInput,
    ) -> plain_graphql::Result<Share> {
        save(ctx, Some(id), input).await
    }
    fn delete_share(&self, ctx: &Context<'_>, id: ID) -> plain_graphql::Result<bool> {
        let state = state(ctx)?;
        let deleted = state.db.share_delete(&id)? > 0;
        if deleted {
            notify_shares_changed(state);
        }
        Ok(deleted)
    }
}

async fn save(
    ctx: &Context<'_>,
    id: Option<ID>,
    input: ShareInput,
) -> plain_graphql::Result<Share> {
    let state = state(ctx)?;
    let input: shares::Input = input.into();
    state
        .file_platform
        .authorize_metadata_paths(
            &input
                .data
                .iter()
                .map(|path| path.real_path.clone())
                .collect::<Vec<_>>(),
        )
        .await?;
    let service = Service::new(state.db.clone(), state.prefs.clone());
    let row = tokio::task::spawn_blocking(move || match id {
        Some(id) => service.update(&id, input),
        None => service.create(input),
    })
    .await??;
    notify_shares_changed(state);
    Ok(Share(row))
}

fn notify_shares_changed(state: &ServerState) {
    let _ = state.events.send(WsEvent::broadcast(SHARES_CHANGED, String::new()));
}
