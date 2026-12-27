use super::{Share, snapshot, state};
use plain_graphql::{Context, ID, Object};

#[derive(Default)]
pub struct ShareHostQuery;

#[Object]
impl ShareHostQuery {
    async fn share(&self, ctx: &Context<'_>, id: ID) -> plain_graphql::Result<Option<Share>> {
        Ok(state(ctx)?.db.share_get(&id)?.map(Share))
    }

    async fn shares(&self, ctx: &Context<'_>) -> plain_graphql::Result<Vec<Share>> {
        snapshot(state(ctx)?)
    }
}
