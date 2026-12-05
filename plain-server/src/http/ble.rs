use crate::server::ServerState;
use plain_libs::anyhow::{Result, ensure};
use plain_libs::axum::{
    body::{Body, to_bytes},
    http::{Request, header},
};
use plain_rs::infrastructure::protocols::ble::{self, HttpRequest, HttpResponse};

mod nearby;

pub(crate) async fn dispatch_incoming(
    state: ServerState,
    remote_host: String,
    characteristic_uuid: String,
    bytes: &[u8],
) -> Result<Vec<u8>> {
    ensure!(
        !remote_host.is_empty() && remote_host.len() + characteristic_uuid.len() <= 4096,
        "Invalid BLE connection facts"
    );
    if characteristic_uuid.eq_ignore_ascii_case(ble::NEARBY_CHAR_UUID) {
        nearby::dispatch(&state, remote_host, bytes).await
    } else {
        ensure!(
            characteristic_uuid.eq_ignore_ascii_case(ble::HTTP_CHAR_UUID),
            "Invalid BLE characteristic"
        );
        dispatch(state, bytes).await
    }
}

pub(crate) async fn dispatch(state: ServerState, data: &[u8]) -> Result<Vec<u8>> {
    use plain_libs::tower::ServiceExt;

    let protected = if ble::file::is_sealed(data) {
        Some(ble::file::open_request(&state.prefs, data)?)
    } else {
        None
    };
    let incoming = HttpRequest::decode(protected.as_ref().map_or(data, |(request, _)| request))?;
    let mut request = Request::builder()
        .method(incoming.method.as_str())
        .uri(incoming.target.as_str())
        .body(Body::from(incoming.body))?;

    // Only expose the bounded exchanges for which BLE has callers or an agreed
    // API contract. Use the public router, not the local/native entry point.
    let file = request.uri().path() == "/fs";
    ensure!(file == protected.is_some(), "BLE file requests must use the encrypted envelope");
    let allowed = match (request.method().as_str(), request.uri().path()) {
        ("GET" | "HEAD", "/fs") => true,
        ("POST", "/init" | "/graphql" | "/peer_graphql" | "/guest_graphql") => true,
        _ => false,
    };
    if !allowed {
        return HttpResponse {
            status: 404,
            headers: Vec::new(),
            body: &[],
        }
        .encode();
    }

    for (key, value) in incoming.headers {
        let repeated = key == "accept";
        ensure!(
            repeated
                || matches!(key.as_str(), "c-id" | "c-cid")
                || (file
                    && matches!(
                        key.as_str(),
                        "range" | "if-range" | "if-none-match" | "if-modified-since"
                    )),
            "Header is not available over BLE HTTP"
        );
        let name = header::HeaderName::from_bytes(key.as_bytes())?;
        let headers = request.headers_mut();
        ensure!(
            repeated || !headers.contains_key(&name),
            "Repeated BLE HTTP header"
        );
        headers.append(name, header::HeaderValue::from_bytes(&value)?);
    }
    let stop = state.stop.clone();
    let response = crate::http::router::build_router(state, stop)
        .oneshot(request)
        .await?;
    let (parts, body) = response.into_parts();
    let headers = parts
        .headers
        .iter()
        .filter_map(|(name, value)| {
            let key = name.as_str();
            (file
                && matches!(
                    key,
                    "content-range"
                        | "content-type"
                        | "content-disposition"
                        | "etag"
                        | "last-modified"
                        | "accept-ranges"
                ))
            .then(|| (key.to_owned(), value.as_bytes().to_vec()))
        })
        .collect();
    let body = to_bytes(body, ble::MAX_BODY).await?;
    let reply = HttpResponse {
        status: parts.status.as_u16(),
        headers,
        body: &body,
    }
    .encode()?;
    match protected {
        Some((_, key)) => key.seal(&reply),
        None => Ok(reply),
    }
}

#[cfg(test)]
#[path = "../../../tests/plain-server/unit/http/ble.rs"]
mod tests;
