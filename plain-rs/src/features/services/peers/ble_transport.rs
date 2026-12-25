use crate::runtime::Runtime as CoreRuntime;
use plain_libs::anyhow::Result;
use std::time::Duration;
#[derive(Default)]
pub struct Runtime;

#[derive(Clone)]
pub(super) struct Connection {
    id: String,
    generation: u64,
}

pub(super) struct Exchange {
    pub response: Vec<u8>,
    connection: Option<Connection>,
}

impl Exchange {
    pub fn connection(&self) -> Option<Connection> { self.connection.clone() }

    pub async fn confirm(&self, state: &CoreRuntime, peer_id: &str) -> Result<()> {
        let Some(connection) = &self.connection else { return Ok(()) };
        state.host.call_current(connection.generation, "bleHttpExchange", plain_libs::serde_json::json!({
            "clientId": peer_id,
            "request": "",
            "confirmConnection": connection.id,
        })).await.map_err(plain_libs::anyhow::Error::msg)?;
        Ok(())
    }
}
impl Runtime {
    /// Runs one outgoing BLE exchange against a peer.
    ///
    /// The whole L2CAP exchange happens inside a single host call: the App opens
    /// the channel, writes the request, reads the response, and returns those
    /// bytes.
    pub async fn exchange(
        &self,
        state: &CoreRuntime,
        client_id: &str,
        bytes: Vec<u8>,
    ) -> Result<Vec<u8>> {
        Ok(self.exchange_with_connection(state, client_id, bytes).await?.response)
    }

    pub(super) async fn exchange_with_connection(
        &self,
        state: &CoreRuntime,
        client_id: &str,
        bytes: Vec<u8>,
    ) -> Result<Exchange> {
        self.exchange_to(state, client_id, bytes, None).await
    }

    pub(super) async fn exchange_bound(
        &self,
        state: &CoreRuntime,
        client_id: &str,
        bytes: Vec<u8>,
        connection: Option<&Connection>,
    ) -> Result<Vec<u8>> {
        Ok(self.exchange_to(state, client_id, bytes, connection).await?.response)
    }

    async fn exchange_to(
        &self,
        state: &CoreRuntime,
        client_id: &str,
        bytes: Vec<u8>,
        connection: Option<&Connection>,
    ) -> Result<Exchange> {
        let generation = state
            .host
            .generation()
            .ok_or_else(|| plain_libs::anyhow::anyhow!("BLE host unavailable"))?;
        if let Some(connection) = connection {
            plain_libs::anyhow::ensure!(connection.generation == generation, "BLE session replaced");
        }
        let mut request = plain_libs::serde_json::json!({
            "request": plain_libs::utils::base64::base64_encode(&bytes),
            "clientId": client_id,
        });
        if let Some(connection) = connection {
            request["connectionId"] = connection.id.clone().into();
        }
        let mut stop = state.stop.clone();
        let wait = state.host.call_wait("bleHttpExchange", request);
        tokio::pin!(wait);
        let reply = tokio::select! {
            result = tokio::time::timeout(Duration::from_secs(120), wait) => result.map_err(|_| plain_libs::anyhow::anyhow!("BLE exchange timed out"))?,
            _ = stop.changed() => return Err(plain_libs::anyhow::anyhow!("BLE core stopped")),
        }.map_err(plain_libs::anyhow::Error::msg)?;
        if !state.host.is_current(generation) {
            plain_libs::anyhow::bail!("BLE host generation changed");
        }
        let encoded = reply
            .get("response")
            .and_then(plain_libs::serde_json::Value::as_str)
            .ok_or_else(|| plain_libs::anyhow::anyhow!("BLE exchange returned no response"))?;
        let connection_id = match reply.get("connectionId") {
            None | Some(plain_libs::serde_json::Value::Null) => None,
            Some(value) => {
                let id = value.as_str().ok_or_else(|| plain_libs::anyhow::anyhow!("Invalid BLE connection ID"))?;
                plain_libs::anyhow::ensure!(!id.is_empty() && id.len() <= 128, "Invalid BLE connection ID");
                Some(id.to_owned())
            }
        };
        if let Some(bound) = connection {
            plain_libs::anyhow::ensure!(connection_id.as_deref() == Some(bound.id.as_str()), "BLE session replaced");
        }
        Ok(Exchange {
            response: plain_libs::utils::base64::base64_decode_checked(encoded)?,
            connection: connection_id.map(|id| Connection { id, generation }),
        })
    }
}

#[cfg(any(test, feature = "test-seams"))]
impl Runtime {
    /// Decodes the request bytes the host was asked to send.
    pub fn request_for_test(&self, params: &plain_libs::serde_json::Value) -> ble::HttpRequest {
        let bytes = plain_libs::utils::base64::base64_decode(
            params["request"].as_str().expect("host request bytes"),
        );
        ble::HttpRequest::decode(&bytes).unwrap()
    }
    /// Builds the host reply body for a given encoded response.
    pub fn reply_for_test(
        &self,
        _params: &plain_libs::serde_json::Value,
        bytes: Vec<u8>,
    ) -> plain_libs::serde_json::Value {
        plain_libs::serde_json::json!({
            "response": plain_libs::utils::base64::base64_encode(&bytes),
        })
    }
}

#[cfg(any(test, feature = "test-seams"))]
use crate::infrastructure::protocols::ble::{self, HttpRequest};
#[cfg(any(test, feature = "test-seams"))]
pub fn test_peer_wire(
    runtime: &Runtime,
    params: &plain_libs::serde_json::Value,
    key: &[u8],
) -> String {
    let HttpRequest { body, .. } = runtime.request_for_test(params);
    String::from_utf8(
        crate::infrastructure::transport::http_request::decrypt_raw(
            key,
            "POST",
            "/peer_graphql",
            &body,
        )
        .unwrap(),
    )
    .unwrap()
}

#[cfg(any(test, feature = "test-seams"))]
pub fn test_channel_wire(
    body: &[u8], key: &[u8; 32], channel: &str, to: &str, public_key: &str,
) -> (String, [u8; 32]) {
    use crate::infrastructure::transport::{channel_request, graphql_request::SignedEnvelope};
    let (plain, response_key) = channel_request::open(key, channel, &channel_request::graphql_info(), body).unwrap();
    let request: SignedEnvelope = plain_libs::serde_json::from_slice(&plain).unwrap();
    assert!(plain_libs::crypto::ed25519_verify(
        public_key, &request.signing_bytes(Some(channel), to), &request.signature,
    ));
    (String::from_utf8(plain).unwrap(), response_key)
}

#[cfg(any(test, feature = "test-seams"))]
pub fn test_seal_peer_request(
    dispatch: &crate::infrastructure::transport::contract::PeerDispatch<'_>, body: &str,
) -> (Vec<u8>, [u8; 32]) {
    dispatch.seal(body).unwrap()
}
#[cfg(any(test, feature = "test-seams"))]
pub fn test_reply(
    runtime: &Runtime,
    params: &plain_libs::serde_json::Value,
    value: plain_libs::serde_json::Value,
    key: &[u8],
) -> plain_libs::serde_json::Value {
    let HttpRequest { body: request, .. } = runtime.request_for_test(params);
    let body = crate::infrastructure::transport::http_response::Context::new(&request)
        .encrypt(key, value.to_string().as_bytes())
        .unwrap();
    runtime.reply_for_test(params, test_response(200, &body).unwrap())
}

#[cfg(any(test, feature = "test-seams"))]
pub fn test_response(status: u16, body: &[u8]) -> Result<Vec<u8>> {
    ble::HttpResponse { status, headers: Vec::new(), body }.encode()
}
