use super::*;
use plain_libs::axum::{response::IntoResponse, routing::get};
use plain_libs::protocols::websocket::WebSocketUpgrade;
use plain_libs::tungstenite::Message as WsMessage;

fn request(method: &str, path: &str) -> RemoteRequest {
    RemoteRequest::parse(
        &serde_json::to_vec(&serde_json::json!({"method": method, "path": path})).unwrap(),
    )
    .unwrap()
}

#[test]
fn accepts_regular_requests_without_an_endpoint_list() {
    let meta = br#"{"method":"POST","path":"/peer_graphql?test=1","clientId":"client","headers":{"c-cid":"peer","Content-Type":"application/octet-stream","host":"localhost","connection":"upgrade","upgrade":"websocket"}}"#;
    let parsed = RemoteRequest::parse(meta).unwrap();
    assert_eq!(parsed.path, "/peer_graphql?test=1");
    assert_eq!(parsed.headers["host"], HOST);
    assert_eq!(parsed.headers["c-cid"], "peer");
    assert_eq!(parsed.headers["c-id"], "client");
    assert_eq!(
        parsed.headers[header::CONTENT_TYPE],
        "application/octet-stream"
    );
    assert!(!parsed.headers.contains_key(header::CONNECTION));
    assert!(!parsed.headers.contains_key(header::UPGRADE));
}

#[test]
fn transport_targets_are_origin_form_only() {
    for target in [
        "http://localhost/health",
        "//example.test/health",
        "/health#fragment",
        "example.test:80",
    ] {
        let meta = serde_json::json!({"method":"GET", "path":target}).to_string();
        assert!(
            matches!(RemoteRequest::parse(meta.as_bytes()), Err(400)),
            "{target}"
        );
    }
}

#[tokio::test]
async fn usb_dispatch_matches_wifi_for_http_routes_and_nonlocal_auth() {
    let directory = plain_libs::temporary::tempdir().unwrap();
    let core = crate::server::ContentServer::open(directory.path()).unwrap();
    let state = core.runtime_state();
    let token = state.token.clone();
    let (_stop, receiver) = watch::channel(false);
    let router = crate::http::router::build_router(state, receiver);
    let wifi = router
        .clone()
        .layer(Extension(ConnectInfo(SocketAddr::from((
            [192, 0, 2, 7],
            1234,
        )))))
        .layer(Extension(ConnectionScheme("http")));
    for (method, path, native_bearer, expected) in [
        ("GET", "/health", false, Some(200)),
        ("POST", "/peer_graphql", false, None),
        ("POST", "/graphql", true, Some(403)),
    ] {
        let mut remote = request(method, path);
        if native_bearer {
            remote.headers.insert(
                header::AUTHORIZATION,
                format!("Bearer {token}").parse().unwrap(),
            );
        }
        let mut network = Request::new(Body::empty());
        *network.method_mut() = remote.method.clone();
        *network.uri_mut() = remote.path.clone();
        *network.headers_mut() = remote.headers.clone();
        let reference = wifi
            .clone()
            .oneshot(network)
            .await
            .unwrap()
            .status()
            .as_u16();
        let ((status, _), _) = open_http(as_remote(router.clone()), remote, &[])
            .await
            .unwrap();
        assert_eq!(status, reference, "{path}");
        if let Some(expected) = expected {
            assert_eq!(status, expected, "{path}");
        }
    }
    core.stop_core().await;
}

#[tokio::test]
async fn forwards_websocket_upgrade_to_the_same_router() {
    let router = Router::new().route(
        "/configured",
        get(|upgrade: WebSocketUpgrade| async move {
            upgrade
                .on_upgrade(|mut socket| async move {
                    if let Some(Ok(WsMessage::Text(message))) = socket.next().await {
                        let _ = socket.send(WsMessage::Text(message)).await;
                    }
                })
                .into_response()
        }),
    );
    let ((status, _), mut channel) =
        open_socket(as_remote(router), request("GET", "/configured"), &[])
            .await
            .unwrap();
    assert_eq!(status, 200);
    assert_eq!(channel.exchange(SEND, b"\x01hello").await.unwrap().0, 200);
    let reply = timeout(Duration::from_secs(1), async {
        loop {
            let (_, bytes) = channel.exchange(READ, b"").await.unwrap();
            if !bytes.is_empty() {
                break bytes;
            }
        }
    })
    .await
    .unwrap();
    assert_eq!(reply, b"\x01hello");
}

#[tokio::test]
async fn response_bodies_are_streamed_in_bounded_frames() {
    let route = Router::new().route("/test", get(|| async { vec![17u8; 2 * MAX_CHUNK + 19] }));
    let ((status, _), mut stream) = open_http(as_remote(route), request("GET", "/test"), &[])
        .await
        .unwrap();
    assert_eq!(status, 200);
    for size in [MAX_CHUNK, MAX_CHUNK, 19, 0] {
        assert_eq!(
            stream.exchange(READ, b"").await.unwrap(),
            (200, vec![17; size])
        );
    }
}

#[tokio::test]
async fn stopped_public_server_invalidates_usb_operations() {
    let (stop, state) = watch::channel(false);
    stop.send_replace(true);
    assert_eq!(while_running(state, async { Ok(()) }).await, Err(503));
}
