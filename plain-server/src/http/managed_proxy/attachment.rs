use super::{current, forward_headers, relay};
use crate::server::ServerState;
use plain_libs::axum::{
    http::StatusCode,
    response::{IntoResponse, Response},
};
use plain_rs::features::services::peers::peer_lan;
use plain_rs::{features::access_error::AccessErrorCode, infrastructure::db::chat_store::peers};
use std::time::Duration;

pub(super) async fn call(
    state: &ServerState,
    target: &str,
    mut parameters: crate::http::fs::Parameters,
    reference: &[u8],
    session: Option<&plain_rs::infrastructure::db::SessionRow>,
    headers: &plain_libs::axum::http::HeaderMap,
) -> Response {
    let Some(id) = std::str::from_utf8(reference)
        .ok()
        .and_then(|value| value.strip_prefix("fsid:"))
        .filter(|id| !id.is_empty())
    else {
        return StatusCode::BAD_REQUEST.into_response();
    };
    parameters.id = id.to_owned();
    let Ok(Some(peer)) = peers::get(&state.db, target) else {
        return StatusCode::BAD_GATEWAY.into_response();
    };
    let response =
        peer_lan::get_attachment(state, &peer, "", Duration::from_secs(30), |client, base| {
            if session.is_some_and(|session| current(state, session).is_err()) {
                return Err(AccessErrorCode::Forbidden.into());
            }
            let url = super::resource_url(base, "fs", &parameters)?;
            Ok(forward_headers(client.get(url), headers))
        })
        .await;
    match response {
        Ok(response) => relay(response, false),
        Err(error) if error.is::<AccessErrorCode>() => StatusCode::FORBIDDEN.into_response(),
        Err(_) => StatusCode::BAD_GATEWAY.into_response(),
    }
}
