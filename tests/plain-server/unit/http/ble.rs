use super::*;
use std::sync::Arc;
use std::time::Duration;
fn fixture() -> (plain_libs::temporary::TempDir, crate::server::ContentServer) {
    let dir = plain_libs::temporary::tempdir().unwrap();
    let prefs =
        Arc::new(plain_rs::features::prefs::Prefs::load(&dir.path().join("system.json")).unwrap());
    let server = crate::server::ContentServer::start(
        dir.path(),
        &plain_libs::utils::base64::base64_encode(&[3; 32]),
        prefs,
    )
    .unwrap();
    (dir, server)
}
#[tokio::test]
async fn removed_ble_websocket_does_not_upgrade() {
    use plain_libs::tokio_tungstenite::tungstenite::client::IntoClientRequest;

    let (_dir, server) = fixture();
    let mut request = format!("ws://127.0.0.1:{}/chat/ble-incoming", server.port)
        .into_client_request()
        .unwrap();
    request.headers_mut().insert(
        "authorization",
        format!(
            "Bearer {}",
            plain_libs::utils::base64::base64_encode(&[3; 32])
        )
        .parse()
        .unwrap(),
    );
    assert!(
        plain_libs::tokio_tungstenite::connect_async(request)
            .await
            .is_err()
    );
    server.shutdown().await;
}

#[tokio::test]
async fn outgoing_completes_in_one_host_call() {
    let (_dir, server) = fixture();
    let state = server.runtime_state();
    let (generation, mut requests) = state.host.connect();
    let task_state = state.clone();
    let task = tokio::spawn(async move {
        task_state
            .ble_transport
            .exchange(
                &task_state,
                "peer",
                HttpRequest::new("POST", "/peer_graphql", vec![0, 255]).header("c-id", task_state.native_client_id().unwrap()).header("c-cid", "频道")
                .encode()
                .unwrap(),
            )
            .await
            .unwrap()
    });
    // Rust asks the host for the whole exchange in a single call, carrying the
    // encoded request — there is no websocket token/handshake in between.
    let call = requests.recv().await.unwrap();
    assert_eq!(call["method"], "bleHttpExchange");
    assert!(call["params"].get("token").is_none());
    let request =
        plain_libs::utils::base64::base64_decode(call["params"]["request"].as_str().unwrap());
    assert_eq!(
        HttpRequest::decode(&request).unwrap(),
        HttpRequest::new("POST", "/peer_graphql", vec![0, 255]).header("c-id", state.native_client_id().unwrap()).header("c-cid", "频道")
    );
    let reply = plain_rs::features::services::peers::ble_transport::test_response(403, &[255, 0]).unwrap();
    state
        .host
        .reply(
            generation,
            plain_libs::serde_json::json!({"id":call["id"],"result":{"response":plain_libs::utils::base64::base64_encode(&reply)}}),
        )
        .unwrap();
    assert_eq!(task.await.unwrap(), reply);
    state.host.disconnect(generation);
    server.shutdown().await;
}
#[tokio::test]
async fn incoming_preserves_file_bytes_without_host_bridge() {
    let (dir, server) = fixture();
    let state = server.runtime_state();
    let payload: Vec<u8> = (0..8192).map(|i| (i % 251) as u8).collect();
    let file = plain_rs::features::chat::attachments::app_file_store::import_bytes(
        &state.db,
        dir.path(),
        &payload,
        "application/octet-stream",
    )
    .unwrap();
    let id = plain_rs::features::files::resource_link::seal(
        &plain_rs::features::files::resource_link::Scope::Session(
            state.native_client_id().unwrap(),
        ),
        &plain_libs::utils::base64::base64_decode(&state.native_url_token().unwrap()),
        &plain_rs::features::files::resource_link::Resource::reference(&format!(
            "fid:{}",
            file.fid_suffix
        )),
    )
    .unwrap();
    let request = HttpRequest::new(
        "GET",
        format!("/fs?{}", plain_rs::features::services::peers::peer_address::download_query(&id)),
        vec![],
    ).header("range", "bytes=0-8191").encode().unwrap();
    use plain_rs::infrastructure::transport::http_response::Context;
    use plain_rs::features::chat::enums::{DeviceType, PeerStatus};
    use plain_rs::infrastructure::db::{DPeer, chat_store::{SaveMode, peers}};
    let token = [83; 32];
    let mut peer = DPeer::new("reader", "Reader", "", None, DeviceType::Phone);
    peer.status = PeerStatus::Paired;
    peer.key = plain_libs::utils::base64::base64_encode(&token);
    peers::save(&state.db, &[peer], SaveMode::Insert).unwrap();
    assert!(dispatch(state.clone(), &request).await.is_err());
    let wire = HttpRequest::decode(&request).unwrap().header("c-id", "reader").encode().unwrap();
    let ciphertext = incoming_exchange(&server, ble::Channel::Http.name(), "fixture", wire.clone())
        .await
        .unwrap();
    let bytes = Context::new(&wire).decrypt_with_aad(&token, &ciphertext).unwrap();
    assert_eq!(ciphertext.len(), bytes.len() + 40);
    let reply = HttpResponse::decode(&bytes).unwrap();
    assert_eq!(reply.status, 206);
    assert_eq!(reply.body, payload);
    assert!(reply.headers.iter().any(|(name, value)| {
        name == "content-range" && value == b"bytes 0-8191/8192"
    }));
    for (query, status) in [
        ("action=PREVIEW&size=SM&v=123", 403),
        ("action=PREVIEW&size=SM&v=123&unexpected=1", 400),
    ] {
        let request = HttpRequest::new("GET", format!("/fs?id=DEMO&{query}"), Vec::new());
        let wire = request.header("c-id", "reader").encode().unwrap();
        let bytes = Context::new(&wire).decrypt_with_aad(&token, &dispatch(state.clone(), &wire).await.unwrap()).unwrap();
        assert_eq!(HttpResponse::decode(&bytes).unwrap().status, status);
    }
    assert!(!state.host.connected());
    server.shutdown().await;
}
async fn incoming_exchange(
    server: &crate::server::ContentServer,
    characteristic: &str,
    address: &str,
    bytes: Vec<u8>,
) -> Option<Vec<u8>> {
    crate::native::management::NativeManagement::new(server.runtime_state())
        .ble_incoming(address.to_owned(), characteristic.to_owned(), bytes)
        .await
        .ok().map(|incoming| incoming.response)
}

#[tokio::test]
async fn nearby_discovery_uses_the_existing_raw_channel_and_shared_identity() {
    let (_dir, server) = fixture();
    let state = server.runtime_state();
    state.prefs.set("device_name", "BLE fixture").unwrap();
    let bytes = incoming_exchange(
        &server,
        ble::Channel::Nearby.name(),
        "radio-source",
        ble::nearby_message(&[], b"DISCOVER:").unwrap(),
    )
    .await
    .unwrap();
    let (metadata, body) = ble::nearby_parts(&bytes).unwrap();
    assert!(metadata.is_empty());
    let value: plain_libs::serde_json::Value = plain_libs::serde_json::from_slice(body).unwrap();
    assert!(
        plain_rs::features::client_identity::parse(value["id"].as_str().unwrap()).is_some(),
        "{value}"
    );
    assert_eq!(value["id"], state.native_client_id().unwrap());
    assert_eq!(value["name"], "BLE fixture");
    assert_eq!(value["deviceType"], "COMPUTER");
    assert_eq!(value["port"], 0);
    assert_eq!(value["bleStreamVersion"], ble::STREAM_VERSION);
    assert!(!state.host.connected());
    server.shutdown().await;
}

#[tokio::test]
async fn incoming_characteristics_are_allowlisted_and_cannot_cross_protocols() {
    let (_dir, server) = fixture();
    let discover = ble::nearby_message(&[], b"DISCOVER:").unwrap();
    assert!(
        incoming_exchange(
            &server,
            "not-a-characteristic",
            "radio-source",
            discover.clone()
        )
        .await
        .is_none()
    );
    assert!(
        incoming_exchange(&server, ble::Channel::Http.name(), "radio-source", discover)
            .await
            .is_none()
    );
    let request = HttpRequest::new("GET", format!("/fs?{}", plain_rs::features::services::peers::peer_address::download_query("fixture")), vec![]).header("c-id", server.runtime_state().native_client_id().unwrap()).header("range", "bytes=0-0")
    .encode()
    .unwrap();
    assert!(
        incoming_exchange(&server, ble::Channel::Nearby.name(), "radio-source", request)
            .await
            .is_none()
    );
    for body in ["UNKNOWN:{}", "PAIR_REQUEST:{}", "DISCOVER_REPLY:{}"] {
        let bytes = incoming_exchange(
            &server,
            ble::Channel::Nearby.name(),
            "radio-source",
            ble::nearby_message(&[], body.as_bytes()).unwrap(),
        )
        .await
        .unwrap();
        assert_eq!(bytes, ble::nearby_message(&[], &[]).unwrap());
    }
    server.shutdown().await;
}

fn signed_nearby_request() -> (
    plain_rs::features::peers::pairing::protocol::PairingRequest,
    [u8; 64],
) {
    let (key, public) = plain_libs::crypto::ed25519_generate();
    let mut request = plain_rs::features::peers::pairing::protocol::PairingRequest {
        to_id: "receiver".into(),
        target_public_key: plain_libs::utils::base64::base64_encode(&[1u8; 32]),
        from_id: "nearby-peer".into(),
        from_ip: String::new(),
        payload: plain_rs::features::peers::pairing::protocol::PairingRequestPayload {
            encryption_public_key: plain_libs::utils::base64::base64_encode(&[41; 32]),
            from_name: "Nearby fixture".into(),
            port: 2443,
            device_type: plain_rs::features::chat::enums::DeviceType::Phone,
            kem_public_key: plain_libs::crypto::ml_kem::PairingKey::generate().unwrap().public_key().unwrap(),
            signature_public_key: plain_libs::utils::base64::base64_encode(&public),
            timestamp: plain_libs::utils::dbtime::now_millis(),
            ips: vec![],
            signature: String::new(),
            aware_supported: false,
            remote_access: false,
        },
    };
    request.payload.signature =
        plain_libs::crypto::ed25519_sign(&key, request.signature_data().as_bytes());
    (request, key)
}

#[tokio::test]
async fn nearby_pairing_preserves_signatures_and_the_actual_radio_return_address() {
    use plain_rs::features::discovery::nearby_wire::Message;
    let (_dir, server) = fixture();
    let state = server.runtime_state();
    let (local_key, _) = plain_libs::crypto::ed25519_generate();
    state
        .prefs
        .set(
            "signature_private_key",
            plain_libs::utils::base64::base64_encode(&local_key[..32]),
        )
        .unwrap();
    let (mut request, requester_key) = signed_nearby_request();
    request.to_id = state.native_client_id().unwrap();
    request.target_public_key = plain_libs::utils::base64::base64_encode(
        &plain_rs::features::prefs::security::signing_keypair(&state.prefs).unwrap()
            [32..],
    );
    request.payload.signature =
        plain_libs::crypto::ed25519_sign(&requester_key, request.signature_data().as_bytes());
    let mut pinned = plain_rs::infrastructure::db::DPeer::new(
        &request.from_id,
        "Fixture",
        "192.0.2.1",
        None,
        plain_rs::features::chat::enums::DeviceType::Phone,
    );
    pinned.public_key = request.payload.signature_public_key.clone();
    plain_rs::infrastructure::db::chat_store::peers::save(
        &state.db,
        &[pinned],
        plain_rs::infrastructure::db::chat_store::SaveMode::Insert,
    )
    .unwrap();
    let mut invalid = request.clone();
    invalid.payload.from_name.push_str("tampered");
    let mut events = state.events.subscribe();
    let body = Message::PairRequest(invalid.payload).wire().unwrap();
    let ack = incoming_exchange(
        &server,
        ble::Channel::Nearby.name(),
        "untrusted-route",
        ble::nearby_message(request.from_id.as_bytes(), body.as_bytes()).unwrap(),
    )
    .await
    .unwrap();
    assert_eq!(ble::nearby_body(&ack).unwrap(), b"1");
    assert!(
        state
            .pairing
            .incoming_target(&request.from_id, &request.payload.signature)
            .is_none()
    );
    assert!(events.try_recv().is_err());
    let body = Message::PairRequest(request.payload.clone())
        .wire()
        .unwrap();
    let ack = incoming_exchange(
        &server,
        ble::Channel::Nearby.name(),
        "actual-radio-source",
        ble::nearby_message(request.from_id.as_bytes(), body.as_bytes()).unwrap(),
    )
    .await
    .unwrap();
    assert_eq!(ble::nearby_body(&ack).unwrap(), b"1");

    let event = events.try_recv().unwrap();
    assert_eq!(event.event_type, "PAIRING_REQUESTED");
    let notice: plain_libs::serde_json::Value =
        plain_libs::serde_json::from_str(&event.payload).unwrap();
    assert_eq!(notice["fromId"], request.from_id);
    assert_eq!(notice["fromIp"], "");
    assert_eq!(notice.as_object().unwrap().len(), 6);
    assert_eq!(notice["verificationCode"].as_str().unwrap().len(), 8);
    assert!(
        state
            .pairing
            .incoming_target(&request.from_id, &request.payload.signature)
            .is_some()
    );
    let (generation, mut calls) = state.host.connect();
    let native = server.native_graphql().unwrap();
    let expected_request_id = request.payload.request_id();
    let requester_target_key = request.target_public_key.clone();
    let mut task = tokio::spawn(async move {
        native
            .execute(plain_graphql::Request::new(
                r#"mutation{respondToPairing(peerId:"nearby-peer",accepted:false)}"#,
            ))
            .await
    });
    let call = tokio::select! {
        result = &mut task => panic!("Pairing response ended before transport: {result:?}"),
        call = tokio::time::timeout(Duration::from_secs(15), calls.recv()) => call.unwrap().unwrap(),
    };
    assert_eq!(call["method"], "pairingNotification");
    assert_eq!(call["params"]["address"], "actual-radio-source");
    let Message::PairingReject(response) =
        Message::parse(call["params"]["body"].as_str().unwrap()).unwrap()
    else {
        panic!("Expected pairing response")
    };
    assert_eq!(response.request_id, expected_request_id);
    assert!(plain_rs::features::peers::pairing::security::verify_reject(
        &response,
        &requester_target_key,
    ));
    state
        .host
        .reply(
            generation,
            plain_libs::serde_json::json!({"id":call["id"],"result":true}),
        )
        .unwrap();
    let response = task.await.unwrap();
    assert!(response.errors.is_empty(), "{:?}", response.errors);
    assert_eq!(response.data.into_json().unwrap()["respondToPairing"], true);
    assert!(
        !plain_rs::infrastructure::db::chat_store::peers::get(&state.db, "nearby-peer")
            .unwrap()
            .unwrap()
            .is_paired()
    );
    state.host.disconnect(generation);
    server.shutdown().await;
}

#[tokio::test]
async fn denying_an_expired_pairing_request_is_acknowledged() {
    use plain_rs::features::discovery::nearby_wire::Message;
    let (_dir, server) = fixture();
    let state = server.runtime_state();
    let (mut request, key) = signed_nearby_request();
    request.to_id = state.native_client_id().unwrap();
    request.target_public_key = plain_libs::utils::base64::base64_encode(
        &plain_rs::features::prefs::security::signing_keypair(&state.prefs).unwrap()
            [32..],
    );
    request.payload.signature =
        plain_libs::crypto::ed25519_sign(&key, request.signature_data().as_bytes());
    let mut events = state.events.subscribe();
    let body = Message::PairRequest(request.payload.clone()).wire().unwrap();
    incoming_exchange(
        &server,
        ble::Channel::Nearby.name(),
        "radio-source",
        ble::nearby_message(request.from_id.as_bytes(), body.as_bytes()).unwrap(),
    )
    .await
    .unwrap();
    assert_eq!(events.try_recv().unwrap().event_type, "PAIRING_REQUESTED");
    state.pairing.age_incoming_for_test(
        &request.from_id,
        plain_rs::features::peers::pairing::sessions::RESPONSE_TIMEOUT,
    );
    let native = server.native_graphql().unwrap();
    for _ in 0..2 {
        let response = native.execute(plain_graphql::Request::new(
            r#"mutation { respondToPairing(peerId: "nearby-peer", accepted: false) }"#,
        )).await;
        assert!(response.errors.is_empty(), "{:?}", response.errors);
        assert_eq!(response.data.into_json().unwrap()["respondToPairing"], true);
    }
    let response = native.execute(plain_graphql::Request::new(
        r#"mutation { respondToPairing(peerId: "nearby-peer", accepted: true) }"#,
    )).await;
    assert!(response.errors.iter().any(|error| error.message == "Pairing expired"));
    assert!(plain_rs::infrastructure::db::chat_store::peers::get(&state.db, &request.from_id)
        .unwrap().is_none());
    server.shutdown().await;
}

#[tokio::test]
async fn nearby_cancel_requires_the_matching_signed_request() {
    use plain_rs::features::discovery::nearby_wire::Message;
    use plain_rs::features::peers::pairing::protocol::PairingCancel;
    let (_dir, server) = fixture();
    let state = server.runtime_state();
    let (mut request, key) = signed_nearby_request();
    request.to_id = state.native_client_id().unwrap();
    request.target_public_key = plain_libs::utils::base64::base64_encode(
        &plain_rs::features::prefs::security::signing_keypair(&state.prefs).unwrap()
            [32..],
    );
    request.payload.signature =
        plain_libs::crypto::ed25519_sign(&key, request.signature_data().as_bytes());
    let mut pinned = plain_rs::infrastructure::db::DPeer::new(
        &request.from_id,
        "Fixture",
        "192.0.2.1",
        None,
        plain_rs::features::chat::enums::DeviceType::Phone,
    );
    pinned.public_key = request.payload.signature_public_key.clone();
    plain_rs::infrastructure::db::chat_store::peers::save(
        &state.db,
        &[pinned],
        plain_rs::infrastructure::db::chat_store::SaveMode::Insert,
    )
    .unwrap();
    let body = Message::PairRequest(request.payload.clone())
        .wire()
        .unwrap();
    let ack = incoming_exchange(
        &server,
        ble::Channel::Nearby.name(),
        "radio-source",
        ble::nearby_message(request.from_id.as_bytes(), body.as_bytes()).unwrap(),
    )
    .await
    .unwrap();
    assert_eq!(ble::nearby_body(&ack).unwrap(), b"1");
    let mut cancel = PairingCancel {
        from_id: request.from_id.clone(),
        to_id: state.native_client_id().unwrap(),
        request_signature: "another-request".into(),
        signature_public_key: request.payload.signature_public_key.clone(),
        timestamp: plain_libs::utils::dbtime::now_millis(),
        signature: String::new(),
    };
    for matching in [false, true] {
        if matching {
            cancel.request_signature = request.payload.signature.clone();
        }
        cancel.signature =
            plain_libs::crypto::ed25519_sign(&key, cancel.signature_data().as_bytes());
        let body = Message::PairCancel(cancel.clone()).wire().unwrap();
        let ack = incoming_exchange(
            &server,
            ble::Channel::Nearby.name(),
            "radio-source",
            ble::nearby_message(&[], body.as_bytes()).unwrap(),
        )
        .await
        .unwrap();
        assert_eq!(ble::nearby_body(&ack).unwrap(), b"1");
        assert_eq!(
            state
                .pairing
                .incoming_target(&request.from_id, &request.payload.signature)
                .is_none(),
            matching
        );
    }
    assert!(
        !plain_rs::infrastructure::db::chat_store::peers::get(&state.db, "nearby-peer")
            .unwrap()
            .unwrap()
            .is_paired()
    );
    server.shutdown().await;
}

#[tokio::test]
async fn ble_forwards_init_and_main_graphql_with_normal_remote_authentication() {
    use plain_libs::serde_json::{Value, from_slice};
    use plain_rs::infrastructure::transport::{http_request, http_response};

    let (_dir, server) = fixture();
    let state = server.runtime_state();
    let mut session = plain_rs::features::services::sessions::create(&state, "BLE test".into()).unwrap();
    session.r#type = plain_rs::features::sessions::SessionType::Login;
    state.db.session_save(&session).unwrap();
    let key = plain_rs::features::sessions::token_key(&session.token).unwrap();
    for (body, expected) in [
        (Vec::new(), false),
        (http_request::encrypt(&key, "/init", "init").unwrap(), true),
    ] {
        let request = HttpRequest::new("POST", "/init", body).header("c-id", &session.client_id);
        let bytes = dispatch(state.clone(), &request.encode().unwrap()).await.unwrap();
        let response = HttpResponse::decode(&bytes).unwrap();
        assert_eq!(response.status, 200);
        assert!(response.headers.is_empty());
        assert_eq!(from_slice::<Value>(response.body).unwrap()["authenticated"], expected);
    }

    let body = http_request::encrypt(&key, "/graphql", r#"{"query":"{app{clientId}}"}"#).unwrap();
    let context = http_response::Context::new(&body);
    let request = HttpRequest::new("POST", "/graphql", body).header("c-id", &session.client_id);
    let bytes = dispatch(state.clone(), &request.encode().unwrap()).await.unwrap();
    let response = HttpResponse::decode(&bytes).unwrap();
    assert_eq!(response.status, 200);
    assert!(response.headers.is_empty());
    let value: Value = from_slice(&context.decrypt(&key, response.body).unwrap()).unwrap();
    assert_eq!(value["data"]["app"]["clientId"], state.native_client_id().unwrap(), "{value}");

    let request = request.header("c-id", &session.client_id);
    assert!(dispatch(state.clone(), &request.encode().unwrap()).await.is_err());
    let request = HttpRequest::new("POST", "/graphql", vec![])
        .header("authorization", format!("Bearer {}", state.token));
    assert!(dispatch(state.clone(), &request.encode().unwrap()).await.is_err());
    state.prefs.set("remote_access", false).unwrap();
    let request = HttpRequest::new("POST", "/init", vec![]).header("c-id", &session.client_id);
    let bytes = dispatch(state, &request.encode().unwrap()).await.unwrap();
    assert_eq!(HttpResponse::decode(&bytes).unwrap().status, 403);
    server.shutdown().await;
}


#[tokio::test]
async fn only_signed_direct_peer_request_returns_authenticated_stream_identity() {
    use plain_rs::features::chat::enums::{DeviceType, PeerStatus};
    use plain_rs::infrastructure::db::{DPeer, chat_store::{SaveMode, peers}};
    use plain_rs::infrastructure::transport::{contract, http_request};
    let (_dir, server) = fixture();
    let state = server.runtime_state();
    let (keypair, public_key) = plain_libs::crypto::ed25519_generate();
    let key = [19u8; 32];
    let mut peer = DPeer::new("paired", "Fixture", "", None, DeviceType::Phone);
    peer.status = PeerStatus::Paired;
    peer.key = plain_libs::utils::base64::base64_encode(&key);
    peer.public_key = plain_libs::utils::base64::base64_encode(&public_key);
    peers::save(&state.db, &[peer], SaveMode::Insert).unwrap();
    let signed = contract::signed_request(
        &keypair, "{ __typename }", plain_libs::serde_json::json!({}), &state.native_client_id().unwrap(),
    ).unwrap();
    let encrypted = http_request::encrypt_raw(&key, "POST", "/peer_graphql", signed.as_bytes()).unwrap();
    let request = HttpRequest::new("POST", "/peer_graphql", encrypted).header("c-id", "paired").encode().unwrap();
    let management = crate::native::management::NativeManagement::new(state.clone());
    let first = management.ble_incoming("opaque".into(), "http".into(), request.clone()).await.unwrap();
    assert_eq!(first.authenticated_peer_id.as_deref(), Some("paired"));
    assert_eq!(HttpResponse::decode(&first.response).unwrap().status, 200);
    let replay = management.ble_incoming("opaque".into(), "http".into(), request).await.unwrap();
    assert_eq!(replay.authenticated_peer_id, None);
    let unsigned = HttpRequest::new("POST", "/peer_graphql", vec![1, 2]).header("c-id", "paired").encode().unwrap();
    let rejected = management.ble_incoming("opaque".into(), "http".into(), unsigned).await.unwrap();
    assert_eq!(rejected.authenticated_peer_id, None);
    server.shutdown().await;
}
