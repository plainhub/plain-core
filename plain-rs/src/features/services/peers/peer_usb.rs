use super::peer_lan::{Failure, authenticated_response, incoming_chunks, limited_chunks};
use crate::infrastructure::transport::{
    contract::PeerDispatch,
    http_response::Context,
    usb::{Route, UsbError},
};
use plain_libs::{
    http::{Request, header},
    http_body_util::Full,
    serde_json::Value,
};

pub(super) async fn send(
    route: &Route,
    dispatch: &PeerDispatch<'_>,
    body: &str,
) -> Result<Value, Failure> {
    let (cipher, key) = dispatch.seal(body).map_err(Failure::Fatal)?;
    let proof = Context::new(&cipher);
    let request = Request::post("/peer_graphql")
        .header(header::HOST, "plainapp-usb")
        .header(header::CONNECTION, "close")
        .header(header::CONTENT_TYPE, "application/octet-stream")
        .header("c-id", dispatch.client_id)
        .header("c-cid", dispatch.channel_id)
        .body(Full::new(cipher.into()))
        .map_err(|error| Failure::Fatal(error.to_string()))?;
    let response = route.request(request).await.map_err(|error| match error {
        UsbError::BeforeSend(error) => Failure::Unavailable(error),
        UsbError::Unconfirmed(error) => {
            Failure::Fatal(format!("USB peer delivery unconfirmed: {error}"))
        }
    })?;
    let status = response.status();
    let body = limited_chunks(incoming_chunks(response.into_body()), 4 * 1024 * 1024)
        .await
        .map_err(|error| Failure::Fatal(error.to_string()))?;
    authenticated_response(status, &body, proof, &key)
}
