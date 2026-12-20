use crate::server::ContentServer;
use plain_libs::utils::base64::base64_encode;
use plain_rs::{
    features::{
        chat::enums::{DeviceType, PeerStatus},
        prefs::Prefs,
        record_id,
        services::{discovery::mdns_runtime::TEST_LOCK, peers::peer_transport},
    },
    infrastructure::{
        db::{
            DPeer,
            chat_store::{SaveMode, peers},
        },
        transport::contract::chat_item_request,
    },
};
use std::{path::Path, sync::Arc, time::Duration};
use tokio::{
    io::{duplex, split},
    sync::watch,
    time::timeout,
};

fn fixture(path: &Path, id: &str, seed: u8) -> (ContentServer, DPeer) {
    let prefs = Arc::new(Prefs::load(&path.join("system.json")).unwrap());
    prefs.set("client_id", id).unwrap();
    let (signing_key, public_key) = plain_libs::crypto::ed25519_generate();
    prefs
        .set("signature_private_key", base64_encode(&signing_key[..32]))
        .unwrap();
    let server = ContentServer::start(path, &base64_encode(&[seed; 32]), prefs).unwrap();
    let mut peer = DPeer::new(id, "USB fixture", "", None, DeviceType::Phone);
    peer.status = PeerStatus::Paired;
    peer.key = base64_encode(&[7; 32]);
    peer.public_key = base64_encode(&public_key);
    peer.encryption_public_key = Some(plain_libs::crypto::hpke::public_key(&[seed; 32]));
    (server, peer)
}

async fn start(server: &ContentServer) {
    let (cert, secret) = plain_libs::tls::generate_pem(&["localhost".into()]).unwrap();
    server.start_public(0, 0, cert, secret).await.unwrap();
}

#[tokio::test]
async fn paired_chat_is_bidirectional_without_ip_and_marks_only_authenticated_routes() {
    let _mdns = TEST_LOCK.lock().await;
    let desktop_dir = plain_libs::temporary::tempdir().unwrap();
    let phone_dir = plain_libs::temporary::tempdir().unwrap();
    let (desktop, desktop_peer) = fixture(
        desktop_dir.path(),
        "706c6169-12ab-8345-9cde-0123456789ab",
        4,
    );
    let (phone, phone_peer) = fixture(phone_dir.path(), "706c6169-34cd-8678-9abc-0123456789cd", 5);
    let (desktop_runtime, phone_runtime) = (desktop.runtime(), phone.runtime());
    peers::save(&desktop_runtime.db, &[phone_peer.clone()], SaveMode::Insert).unwrap();
    peers::save(&phone_runtime.db, &[desktop_peer.clone()], SaveMode::Insert).unwrap();
    start(&desktop).await;
    start(&phone).await;

    let (host, accessory) = duplex(256);
    let phone_link = phone.usb_accessory();
    let phone_server = tokio::spawn(async move {
        let (read, write) = split(accessory);
        phone_link.serve(read, write).await
    });
    let (stop, cancellation) = watch::channel(false);
    let desktop_link = desktop.connect_usb_host(host, cancellation).await.unwrap();
    let mut closed = desktop_link.closed();
    assert_eq!(desktop_link.client_id(), phone_peer.id);
    desktop_link.probe_remote_access().await.unwrap();
    assert!(
        desktop_runtime
            .usb_routes
            .candidate(&phone_peer, false)
            .is_none()
    );
    assert!(
        phone_runtime
            .usb_routes
            .candidate(&desktop_peer, false)
            .is_none()
    );

    let content =
        r#"{"type":"MESSAGE","value":{"text":"USB fixture","format":"PLAIN","items":[]}}"#;
    let outgoing_id = record_id::generate();
    let incoming_id = record_id::generate();
    let outgoing = chat_item_request(&outgoing_id, content).unwrap();
    let incoming = chat_item_request(&incoming_id, content).unwrap();
    let key = [7; 32];
    let (sent, received) = timeout(Duration::from_secs(4), async {
        tokio::join!(
            peer_transport::send(desktop_runtime, &phone_peer, "", &key, &outgoing),
            peer_transport::send(phone_runtime, &desktop_peer, "", &key, &incoming),
        )
    })
    .await
    .unwrap();
    assert_eq!(sent.unwrap()["data"]["createChatItem"]["id"], outgoing_id);
    assert_eq!(
        received.unwrap()["data"]["createChatItem"]["id"],
        incoming_id
    );
    assert!(
        desktop_runtime
            .usb_routes
            .candidate(&phone_peer, false)
            .is_some()
    );
    assert!(
        phone_runtime
            .usb_routes
            .candidate(&desktop_peer, false)
            .is_some()
    );

    stop.send(true).unwrap();
    let _ = timeout(Duration::from_secs(2), closed.wait_for(|closed| *closed))
        .await
        .unwrap();
    phone_server.await.unwrap().unwrap();
    assert!(
        desktop_runtime
            .usb_routes
            .candidate(&phone_peer, true)
            .is_none()
    );
    assert!(
        phone_runtime
            .usb_routes
            .candidate(&desktop_peer, true)
            .is_none()
    );
    desktop.stop_core().await;
    phone.stop_core().await;
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
#[tokio::test]
async fn authenticated_usb_upload_round_trips_through_real_file_routes() {
    use crate::http::upload::tests::multipart_fixture;
    use plain_libs::{
        axum::body::{Body, to_bytes},
        http::{Request, StatusCode, header},
        http_body_util::Full,
        serde_json::json,
        utils::base64::base64_decode,
    };
    use plain_rs::features::{
        files::resource_link::{Resource, Scope, seal},
        services::sessions::create,
        sessions::{SessionType, token_key},
    };

    let _mdns = TEST_LOCK.lock().await;
    let desktop_dir = plain_libs::temporary::tempdir().unwrap();
    let phone_dir = plain_libs::temporary::tempdir().unwrap();
    let files = plain_libs::temporary::tempdir().unwrap();
    let (desktop, _) = fixture(
        desktop_dir.path(),
        "706c6169-12ab-8345-9cde-0123456789ab",
        4,
    );
    let (phone, _) = fixture(phone_dir.path(), "706c6169-34cd-8678-9abc-0123456789cd", 5);
    start(&desktop).await;
    start(&phone).await;
    let state = phone.runtime_state();
    let mut session = create(&state, "USB file fixture".into()).unwrap();
    session.r#type = SessionType::Login;
    state.db.session_save(&session).unwrap();

    let (host, accessory) = duplex(16 * 1024);
    let phone_link = phone.usb_accessory();
    let serving = tokio::spawn(async move {
        let (input, output) = split(accessory);
        phone_link.serve(input, output).await
    });
    let (stop, cancellation) = watch::channel(false);
    let link = desktop.connect_usb_host(host, cancellation).await.unwrap();

    timeout(Duration::from_secs(15), async {
        let data = (0..2 * 1024 * 1024 + 17)
            .map(|i| (i % 251) as u8)
            .collect::<Vec<_>>();
        let (content_type, body) = multipart_fixture(
            "/upload",
            &base64_decode(&session.token),
            json!({"dir": files.path(), "size": data.len()}),
            &data,
            false,
        );
        let upload = Request::post("/upload")
            .header(header::HOST, "plainapp-usb")
            .header("c-id", &session.client_id)
            .header(header::CONTENT_TYPE, content_type)
            .header(header::TRANSFER_ENCODING, "chunked")
            .body(Full::new(body.into()))
            .unwrap();
        let response = link.route.request(upload).await.unwrap();
        assert_eq!(response.status(), StatusCode::CREATED);
        let _ = to_bytes(Body::new(response.into_body()), 1024)
            .await
            .unwrap();

        let path = files.path().join("part.bin");
        assert_eq!(std::fs::read(&path).unwrap(), data);
        let token = seal(
            &Scope::Session(session.client_id),
            &token_key(&session.url_token).unwrap(),
            &Resource::reference(path.to_str().unwrap()),
        )
        .unwrap();
        let url = format!("/fs?id={token}&action=DOWNLOAD");
        for range in [None, Some("bytes=65533-196615")] {
            let mut request = Request::get(&url).header(header::HOST, "plainapp-usb");
            if let Some(range) = range {
                request = request.header(header::RANGE, range);
            }
            let response = link
                .route
                .request(request.body(Full::default()).unwrap())
                .await
                .unwrap();
            let expected = if range.is_some() {
                assert_eq!(response.status(), StatusCode::PARTIAL_CONTENT);
                assert_eq!(
                    response.headers()[header::CONTENT_RANGE],
                    format!("bytes 65533-196615/{}", data.len())
                );
                &data[65533..=196615]
            } else {
                assert_eq!(response.status(), StatusCode::OK);
                &data[..]
            };
            assert_eq!(
                to_bytes(Body::new(response.into_body()), data.len())
                    .await
                    .unwrap(),
                expected
            );
        }
    })
    .await
    .unwrap();

    stop.send(true).unwrap();
    serving.await.unwrap().unwrap();
    desktop.stop_core().await;
    phone.stop_core().await;
}

#[tokio::test]
async fn usb_network_serves_both_https_directions_and_expires_on_disconnect() {
    let _mdns = TEST_LOCK.lock().await;
    let a = plain_libs::temporary::tempdir().unwrap();
    let b = plain_libs::temporary::tempdir().unwrap();
    let (desktop, local) = fixture(a.path(), "706c6169-12ab-8345-9cde-0123456789ab", 4);
    let (phone, remote) = fixture(b.path(), "706c6169-34cd-8678-9abc-0123456789cd", 5);
    start(&desktop).await;
    start(&phone).await;
    let (host, accessory) = duplex(4096);
    let peripheral = phone.usb_accessory();
    let service = tokio::spawn(async move {
        let (read, write) = split(accessory);
        peripheral.serve(read, write).await
    });
    let (stop, cancellation) = watch::channel(false);
    let link = desktop.connect_usb_host(host, cancellation).await.unwrap();
    link.probe_remote_access().await.unwrap();
    let client = plain_libs::protocols::http_client::builder()
        .no_proxy().danger_accept_invalid_certs(true).timeout(Duration::from_secs(3)).build().unwrap();
    let mut urls = Vec::new();
    for (server, id) in [(&desktop, &remote.id), (&phone, &local.id)] {
        let snapshot = server.runtime().nearby_devices.snapshot();
        let device = snapshot.devices.iter().find(|device| device.id == *id)
            .expect("USB endpoint must be discoverable without a network advertisement");
        let address = plain_rs::infrastructure::transport::lan::best(&device.ips, &[]);
        assert!(address.starts_with("fd"));
        let url = format!("https://[{address}]:{}/health", device.port);
        assert!(client.get(&url).send().await.unwrap().status().is_success());
        let socket = format!("wss://[{address}]:{}/auth?cid={}", device.port, server.runtime().native_client_id().unwrap());
        let ws = plain_rs::features::services::peers::status_socket::connect(&socket).await.unwrap();
        drop(ws);
        let candidates = vec!["192.0.2.1".to_string(), address.clone()];
        assert_eq!(plain_rs::infrastructure::transport::lan::best_host(&candidates, &[]), address);
        urls.push((url, candidates));
    }
    use plain_rs::features::services::discovery::{pairing_attempts, pairing_confirmation};
    let mut incoming = phone.runtime().events.subscribe();
    let mut outgoing = desktop.runtime().events.subscribe();
    pairing_attempts::start(desktop.runtime(), remote.id.clone(), pairing_attempts::Mode::Chat, None, None).await.unwrap();
    timeout(Duration::from_secs(10), async {
        let request = loop {
            let event = incoming.recv().await.unwrap();
            if event.event_type == "PAIRING_REQUESTED" {
                break plain_libs::serde_json::from_str::<plain_libs::serde_json::Value>(&event.payload).unwrap();
            }
        };
        assert_eq!(request["fromId"], local.id);
        assert!(request["fromIp"].as_str().unwrap().starts_with("fd"));
        assert!(peers::get(&phone.runtime().db, &local.id).unwrap().is_none());
        loop {
            let event = outgoing.recv().await.unwrap();
            assert_ne!(event.event_type, "PAIRING_FAILED", "{}", event.payload);
            if event.event_type == "PAIRING_STARTED" {
                let started = plain_libs::serde_json::from_str::<plain_libs::serde_json::Value>(&event.payload).unwrap();
                assert!(started["verificationCode"].is_string());
                assert_eq!(request["verificationCode"], started["verificationCode"]);
                break;
            }
        }
        pairing_confirmation::respond(phone.runtime(), &local.id, true, true).await.unwrap();
        loop {
            let event = outgoing.recv().await.unwrap();
            assert_ne!(event.event_type, "PAIRING_FAILED", "{}", event.payload);
            if event.event_type == "PAIRING_COMPLETED" { break; }
        }
    }).await.unwrap();
    assert!(peers::get(&desktop.runtime().db, &remote.id).unwrap().unwrap().is_paired());
    assert!(peers::get(&phone.runtime().db, &local.id).unwrap().unwrap().is_paired());
    let mut closed = link.closed();
    stop.send_replace(true);
    timeout(Duration::from_secs(3), closed.wait_for(|done| *done)).await.unwrap().unwrap();
    service.await.unwrap().unwrap();
    for (url, candidates) in urls {
        assert_eq!(plain_rs::infrastructure::transport::lan::best_host(&candidates, &[]), candidates[0]);
        assert_eq!(plain_rs::infrastructure::transport::lan::best_host(&candidates[1..], &[]), "");
        assert!(client.get(url).send().await.is_err());
    }
    desktop.stop_core().await;
    phone.stop_core().await;
}
