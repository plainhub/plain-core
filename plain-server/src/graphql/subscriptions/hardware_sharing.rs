use crate::{
    graphql::executor::{RequestClient, VerifiedRemoteSession},
    http::auth::public_gate,
    server::ServerState,
};
use futures_util::{
    StreamExt,
    stream::{self, BoxStream},
};
use plain_graphql::{Context, Enum, Error, ID, Object, Result, SimpleObject, Subscription};
use plain_rs::features::{
    access_error::AccessErrorCode::NoPermission,
    services::hardware_sharing::{self, CameraFacing, CloseReason, HardwareType, Session, Status},
    services::sessions,
};
use std::sync::Arc;
use subtle::ConstantTimeEq;
use tokio::sync::broadcast::error::RecvError;

pub(super) const SPEC: plain_rs::infrastructure::protocols::graphql::events::EventSpec =
    plain_rs::infrastructure::protocols::graphql::events::EventSpec {
        field: "hardwareSessionChanged",
        event: "",
        aliases: &[],
        invalidation: false,
        selection: "",
        access: &[],
        capability: None,
    };

#[derive(Clone, Copy, Debug, Eq, PartialEq, Enum)]
enum HardwareSessionStatus {
    Ready,
    Active,
    Closed,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Enum)]
enum HardwareSessionCloseReason {
    Timeout,
    Stopped,
    Disconnected,
    Revoked,
}

#[derive(SimpleObject, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct CameraControls {
    min_zoom_percent: i32,
    max_zoom_percent: i32,
    zoom_percent: i32,
    torch_available: bool,
    torch: bool,
}

#[derive(SimpleObject)]
struct HardwareSession {
    id: ID,
    peer_id: ID,
    r#type: HardwareType,
    status: HardwareSessionStatus,
    close_reason: Option<HardwareSessionCloseReason>,
    camera_facing: Option<CameraFacing>,
    available_camera_facings: Vec<CameraFacing>,
}

impl From<Session> for HardwareSession {
    fn from(value: Session) -> Self {
        let (status, close_reason) = match value.status {
            Status::Ready => (HardwareSessionStatus::Ready, None),
            Status::Active => (HardwareSessionStatus::Active, None),
            Status::Closed(reason) => (
                HardwareSessionStatus::Closed,
                Some(match reason {
                    CloseReason::Timeout => HardwareSessionCloseReason::Timeout,
                    CloseReason::Stopped => HardwareSessionCloseReason::Stopped,
                    CloseReason::Disconnected => HardwareSessionCloseReason::Disconnected,
                    CloseReason::Revoked => HardwareSessionCloseReason::Revoked,
                }),
            ),
        };
        Self {
            id: ID(value.id),
            peer_id: ID(value.peer_id),
            r#type: value.kind,
            status,
            close_reason,
            camera_facing: value.camera_facing,
            available_camera_facings: value.available_camera_facings,
        }
    }
}

pub(crate) struct Owner {
    pub(crate) id: String,
    pub(crate) key: Arc<[u8]>,
}

impl Owner {
    fn from_request(ctx: &Context<'_>, state: &ServerState) -> Result<Self> {
        let owner = Self {
            id: ctx
                .data_opt::<RequestClient>()
                .ok_or(NoPermission)?
                .client_id()
                .to_owned(),
            key: ctx
                .data_opt::<VerifiedRemoteSession>()
                .ok_or(NoPermission)?
                .0
                .clone(),
        };
        if public_gate::is_local(ctx) || !owner.is_current(state) {
            return Err(NoPermission.into());
        }
        Ok(owner)
    }

    fn current_key(state: &ServerState, id: &str) -> Option<Vec<u8>> {
        if *state.stop.borrow() || !state.prefs.get_or("remote_access", true) {
            return None;
        }
        sessions::key(&state.db, id).ok().flatten()
    }

    pub(crate) fn from_client(state: &ServerState, id: String) -> Option<Self> {
        let key = Self::current_key(state, &id)?.into();
        Some(Self { id, key })
    }

    pub(crate) fn is_current(&self, state: &ServerState) -> bool {
        Self::current_key(state, &self.id)
            .is_some_and(|key| bool::from(self.key.as_ref().ct_eq(&key)))
    }
}

fn owner(ctx: &Context<'_>, state: &ServerState) -> Result<Option<Owner>> {
    if public_gate::is_local(ctx) {
        Ok(None)
    } else {
        Owner::from_request(ctx, state).map(Some)
    }
}

async fn camera_command<T: serde::de::DeserializeOwned>(
    ctx: &Context<'_>,
    id: ID,
    facing: CameraFacing,
    method: &'static str,
    zoom: Option<i32>,
    torch: Option<bool>,
) -> Result<T> {
    let state = ctx.data::<ServerState>()?;
    let owner = Owner::from_request(ctx, state)?;
    if !state
        .hardware_sharing
        .snapshot(Some(&owner.id))
        .iter()
        .any(|session| {
            session.id == id.as_str()
                && session.status == Status::Active
                && session.kind == HardwareType::Camera
                && session.camera_facing == Some(facing)
        })
    {
        return Err(NoPermission.into());
    }
    let mut params =
        plain_libs::serde_json::json!({"id":id.as_str(),"front":facing == CameraFacing::Front});
    if let Some(value) = zoom {
        params["zoomPercent"] = value.into();
    }
    if let Some(value) = torch {
        params["torch"] = value.into();
    }
    let reply = state.host.call(method, params).await.map_err(Error::new)?;
    plain_libs::serde_json::from_value(reply).map_err(Error::from)
}

#[derive(Default)]
pub struct HardwareSharingQuery;

#[Object]
impl HardwareSharingQuery {
    async fn camera_controls(
        &self,
        ctx: &Context<'_>,
        id: ID,
        facing: CameraFacing,
    ) -> Result<CameraControls> {
        camera_command(ctx, id, facing, "systemCameraControls", None, None).await
    }

    async fn hardware_sessions(&self, ctx: &Context<'_>) -> Result<Vec<HardwareSession>> {
        let state = ctx.data::<ServerState>()?;
        let owner = owner(ctx, state)?;
        Ok(state
            .hardware_sharing
            .snapshot(owner.as_ref().map(|owner| owner.id.as_str()))
            .into_iter()
            .map(Into::into)
            .collect())
    }
}

#[derive(Default)]
pub struct HardwareSharingMutation;

#[Object]
impl HardwareSharingMutation {
    async fn start_hardware_session(
        &self,
        ctx: &Context<'_>,
        r#type: HardwareType,
    ) -> Result<HardwareSession> {
        let state = ctx.data::<ServerState>()?;

        let owner = Owner::from_request(ctx, state)?;
        plain_rs::features::services::capabilities::require(
            &state.host,
            r#type.access().capability().unwrap(),
        )
        .await
        .map_err(Error::from)?;
        // Serialize admission with peer removal so a revoked peer cannot reserve a new session.
        let _pairing = state
            .pairing_runtime
            .commit
            .lock()
            .map_err(|_| Error::new("Hardware sharing unavailable"))?;
        if !owner.is_current(state) {
            return Err(NoPermission.into());
        }
        state
            .hardware_sharing
            .start(owner.id, r#type)
            .map(Into::into)
            .map_err(|error| match error {
                hardware_sharing::Error::PermissionDisabled
                | hardware_sharing::Error::InvalidIdentity => NoPermission.into(),
                hardware_sharing::Error::Busy => Error::new("Hardware is already in use"),
                hardware_sharing::Error::Unavailable => Error::new("Hardware is unavailable"),
            })
    }

    async fn set_camera_zoom(
        &self,
        ctx: &Context<'_>,
        id: ID,
        facing: CameraFacing,
        zoom_percent: i32,
    ) -> Result<CameraControls> {
        if zoom_percent <= 0 {
            return Err(Error::new("Invalid zoom"));
        }
        camera_command(
            ctx,
            id,
            facing,
            "systemSetCameraZoom",
            Some(zoom_percent),
            None,
        )
        .await
    }

    async fn set_camera_torch(
        &self,
        ctx: &Context<'_>,
        id: ID,
        facing: CameraFacing,
        enabled: bool,
    ) -> Result<CameraControls> {
        camera_command(ctx, id, facing, "systemSetCameraTorch", None, Some(enabled)).await
    }

    async fn request_camera_key_frame(
        &self,
        ctx: &Context<'_>,
        id: ID,
        facing: CameraFacing,
    ) -> Result<bool> {
        camera_command(ctx, id, facing, "systemRequestCameraKeyFrame", None, None).await
    }

    async fn set_camera_facing(
        &self,
        ctx: &Context<'_>,
        id: ID,
        facing: CameraFacing,
    ) -> Result<HardwareSession> {
        let state = ctx.data::<ServerState>()?;
        let owner = Owner::from_request(ctx, state)?;
        state
            .hardware_sharing
            .set_camera_facing(id.as_str(), &owner.id, facing)
            .await
            .map(Into::into)
            .map_err(|_| Error::new("Camera is unavailable"))
    }

    async fn stop_hardware_session(&self, ctx: &Context<'_>, id: ID) -> Result<bool> {
        let state = ctx.data::<ServerState>()?;
        let owner = owner(ctx, state)?;
        Ok(state
            .hardware_sharing
            .stop(id.as_str(), owner.as_ref().map(|owner| owner.id.as_str())))
    }
}

#[derive(Default)]
pub struct HardwareSharingSubscriptions;

#[Subscription]
impl HardwareSharingSubscriptions {
    async fn hardware_session_changed(
        &self,
        ctx: &Context<'_>,
    ) -> Result<BoxStream<'static, Result<HardwareSession>>> {
        let state = ctx.data::<ServerState>()?.clone();
        let owner = owner(ctx, &state)?;
        let rx = state.hardware_sharing.subscribe();
        if let Some(ready) = ctx.data_opt::<super::session::SubscriptionReady>() {
            ready.0.send_replace(true);
        }
        Ok(stream::unfold(
            (rx, state, owner, false),
            |(mut rx, state, owner, ended)| async move {
                if ended {
                    return None;
                }
                loop {
                    match rx.recv().await {
                        Ok(event) => {
                            if let Some(owner) = &owner {
                                if !owner.is_current(&state) {
                                    return None;
                                }
                                if event.peer_id != owner.id {
                                    continue;
                                }
                            }
                            return Some((Ok(event.into()), (rx, state, owner, false)));
                        }
                        Err(RecvError::Lagged(_)) => {
                            return Some((
                                Err(Error::new("Refresh hardware sessions and resubscribe")),
                                (rx, state, owner, true),
                            ));
                        }
                        Err(RecvError::Closed) => return None,
                    }
                }
            },
        )
        .boxed())
    }
}

#[cfg(test)]
#[path = "../../../../tests/plain-server/unit/graphql/subscriptions/hardware_sharing.rs"]
mod tests;
