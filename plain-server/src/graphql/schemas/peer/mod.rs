mod mutation;

mod query;

use crate::server::ServerState;
use mutation::Mutation;
use plain_graphql::{EmptySubscription, Schema};
use plain_rs::infrastructure::transport::auth::AuthenticatedPeer;
use query::Query;

struct PeerContext {
    state: ServerState,
    authenticated: AuthenticatedPeer,
    channel_id: String,
}

pub(crate) type PeerSchema = Schema<Query, Mutation, EmptySubscription>;

pub(crate) fn schema() -> PeerSchema {
    Schema::build(Query, Mutation, EmptySubscription)
        .register_output_type::<plain_rs::infrastructure::types::Long>()
        .register_output_type::<plain_rs::features::chat::enums::PeerStatus>()
        .limit_depth(16)
        .limit_complexity(256)
        .finish()
}

#[cfg(test)]
pub(crate) async fn execute(
    state: &ServerState,
    client_id: &str,
    channel_id: &str,
    body: &[u8],
) -> (u16, Vec<u8>) {
    let (status, response, _) = execute_with_identity(state, client_id, channel_id, body).await;
    (status, response)
}

pub(crate) async fn execute_with_identity(
    state: &ServerState,
    client_id: &str,
    channel_id: &str,
    body: &[u8],
) -> (u16, Vec<u8>, Option<String>) {
    use plain_rs::infrastructure::transport::auth;
    let result = auth::authenticate(&state.db, &state.prefs, client_id, channel_id, body);
    let authenticated = match result {
        Ok(authenticated) => authenticated,
        Err(error) => return (error.http_status(), vec![], None),
    };
    let request = match plain_libs::serde_json::from_str::<plain_graphql::Request>(
        &authenticated.graphql_json,
    ) {
        Ok(request) => request,
        Err(_) => return (400, vec![], None),
    };
    let verified_peer = (channel_id.is_empty() && authenticated.peer.is_paired()).then(|| authenticated.peer.id.clone());
    let key = authenticated.key.clone();
    let response = state
        .peer_schema
        .execute(request.data(PeerContext {
            state: state.clone(),
            authenticated,
            channel_id: channel_id.into(),
        }))
        .await;
    let response = crate::graphql::executor::error_codes(response);
    let context = plain_rs::infrastructure::transport::http_response::Context::new(body);
    match plain_libs::serde_json::to_vec(&response) {
        Ok(body) => context
            .encrypt(&key, &body)
            .map(|body| (200, body, verified_peer))
            .unwrap_or((500, vec![], None)),
        Err(_) => (500, vec![], None),
    }
}

#[cfg(test)]
#[path = "../../../../../tests/plain-server/unit/graphql/schemas/peer/mod.rs"]
mod tests;
