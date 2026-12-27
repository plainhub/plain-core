pub mod mutation;
pub mod query;

use crate::graphql::types::parse_instant;
use crate::server::ServerState;
use plain_graphql::{Context, ID, Object};
use plain_rs::features::files::shares::{Service, SharePath};
use plain_rs::features::services::peers::shared_client;
use plain_rs::infrastructure::db::ShareRow;
use plain_rs::infrastructure::types::Instant;

pub(crate) struct Share(ShareRow);

#[Object]
impl Share {
    async fn id(&self) -> ID {
        self.0.id.clone().into()
    }

    async fn name(&self) -> &str {
        &self.0.name
    }

    async fn password(&self) -> &str {
        &self.0.password
    }

    async fn expires_at(&self) -> plain_graphql::Result<Option<Instant>> {
        self.0.expires_at.as_deref().map(parse_instant).transpose()
    }

    async fn read_only(&self) -> bool {
        self.0.read_only
    }

    async fn data(&self) -> plain_graphql::Result<Vec<SharePath>> {
        Ok(Service::roots(&self.0)?)
    }

    async fn url(&self, ctx: &Context<'_>) -> plain_graphql::Result<String> {
        Ok(shared_client::own_link(ctx.data::<ServerState>()?, &self.0.id).await?.page_url)
    }
}

pub(crate) fn snapshot(state: &ServerState) -> plain_graphql::Result<Vec<Share>> {
    Ok(state.db.share_list()?.into_iter().map(Share).collect())
}

fn state<'a>(ctx: &'a Context<'_>) -> plain_graphql::Result<&'a ServerState> {
    let state = ctx.data::<ServerState>()?;
    crate::http::auth::public_gate::require(
        ctx,
        &state.prefs,
        &[plain_rs::features::access::AccessFeature::Files],
    )?;
    Ok(state)
}

#[cfg(test)]
#[path = "../../../../../tests/plain-server/unit/graphql/resolvers/shares/mod.rs"]
mod tests;
