use crate::infrastructure::protocols::ble;
use crate::runtime::Runtime as CoreRuntime;
use plain_libs::anyhow::Result;
use std::time::Duration;
#[derive(Default)]
pub struct Runtime;
impl Runtime {
    /// Runs one outgoing BLE exchange against a peer.
    ///
    /// The whole GATT exchange happens inside a single host call: the App opens
    /// the link, writes the request frames, reads the response, and returns the
    /// assembled response bytes. There is no same-process websocket hop — the
    /// per-frame codec runs over the fast JNI FFI inside the App, so the only
    /// cross-language cost is this one call per *message*, not one per frame.
    pub async fn exchange(
        &self,
        state: &CoreRuntime,
        peer: &crate::infrastructure::db::DPeer,
        bytes: Vec<u8>,
    ) -> Result<Vec<u8>> {
        let generation = state
            .host
            .generation()
            .ok_or_else(|| plain_libs::anyhow::anyhow!("BLE host unavailable"))?;
        let request = plain_libs::serde_json::json!({
            "request": plain_libs::utils::base64::base64_encode(&bytes),
            "clientId": peer.id,
            "peer": peer,
        });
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
        Ok(plain_libs::utils::base64::base64_decode_checked(encoded)?)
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
use crate::infrastructure::protocols::ble::HttpRequest;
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
