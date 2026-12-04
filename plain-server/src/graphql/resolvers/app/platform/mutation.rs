use super::require_capability;
use crate::server::ServerState;
use plain_graphql::{Context, Object, Result};
use plain_rs::features::access::AccessFeature;
use plain_rs::features::access_error::AccessErrorCode;
use plain_rs::features::capability::Capability;
use plain_rs::infrastructure::events::WsEvent;

#[derive(Default)]
pub struct PlatformMutation;

#[Object]
impl PlatformMutation {
    async fn format_disk(&self, ctx: &Context<'_>, path: String) -> Result<bool> {
        require_capability(ctx, Capability::DiskManager).await?;
        Ok(plain_rs::features::services::disks::format(
            ctx.data::<ServerState>()?,
            ctx.data::<String>()?,
            path,
        )
        .await?)
    }

    async fn refresh_volume_sizes(&self, ctx: &Context<'_>) -> Result<bool> {
        let state = ctx.data::<ServerState>()?;
        crate::http::auth::public_gate::require(ctx, &state.prefs, &[AccessFeature::Files])?;
        state.file_platform.mounts_with_sizes(
            plain_rs::features::services::files::mounts::SizeRequest::Refresh(&state.events),
        ).await?;
        Ok(true)
    }

    async fn set_volume_name(
        &self,
        ctx: &Context<'_>,
        id: plain_graphql::ID,
        name: String,
    ) -> Result<bool> {
        if !crate::http::auth::public_gate::require_granted(ctx, &[AccessFeature::Files]).await? {
            return Err(AccessErrorCode::NoPermission.into());
        }
        let state = ctx.data::<ServerState>()?;
        state
            .file_platform
            .set_volume_name(id.to_string(), name, crate::http::auth::public_gate::is_local(ctx))
            .await?;
        let _ = state.events.send(WsEvent::volume_changed());
        Ok(true)
    }
}
