use plain_libs::utils::base64::base64_encode;
use plain_rs::features::services::discovery::pairing;
use plain_rs::features::services::discovery::pairing_attempts::Mode;
use std::sync::Arc;

fn fixture(id: &str) -> (plain_libs::temporary::TempDir, crate::server::ContentServer) {
    let directory = plain_libs::temporary::tempdir().unwrap();
    let prefs = Arc::new(
        plain_rs::features::prefs::Prefs::load(&directory.path().join("system.json")).unwrap(),
    );
    let (key, _) = plain_libs::crypto::ed25519_generate();
    prefs.set("client_id", id).unwrap();
    prefs
        .set("signature_private_key", base64_encode(&key[..32]))
        .unwrap();
    let server =
        crate::server::ContentServer::start(directory.path(), &base64_encode(&[3; 32]), prefs)
            .unwrap();
    (directory, server)
}
fn device() -> pairing::Device {
    pairing::Device {
        name: "Fixture".into(),
        port: 2443,
        device_type: plain_rs::features::chat::enums::DeviceType::Phone,
        ips: vec![],
        aware_supported: false,
        remote_access: false,
    }
}
#[tokio::test]
async fn scanned_qr_uses_one_tls_request_and_waits_for_local_approval() {
    use plain_libs::serde_json::json;
    use plain_rs::features::services::discovery::{pairing_attempts, pairing_qr};
    let a = "706c6169-f9bd-8908-9bd5-f02ea4f40dea";
    let b = "706c6169-a13e-8ac0-9d42-e0221c9fec7e";
    let (_a_dir, a_server) = fixture(a);
    let (_b_dir, b_server) = fixture(b);
    let mut ports = Vec::new();
    for server in [&a_server, &b_server] {
        let (cert, key) = plain_libs::tls::generate_pem(&["localhost".into()]).unwrap();
        let (_, port) = server.start_public(0, 0, cert, key).await.unwrap();
        ports.push(port);
    }
    let local = a_server.runtime_state().core;
    let remote = b_server.runtime_state().core;
    assert!(pairing_attempts::start(&remote, a.into(), Mode::Chat, None, None).await.is_err());
    let mut advertised = device();
    advertised.port = ports[0];
    advertised.ips.push("127.0.0.1".into());
    let qr = pairing_qr::create_display(&local, a.into(), advertised).unwrap();
    let a_api = a_server.native_graphql().unwrap();
    let b_api = b_server.native_graphql().unwrap();
    let parsed = b_api.execute(plain_graphql::Request::new("query($code:String!){parsePairingQrCode(code:$code){id}}")
        .variables(plain_graphql::Variables::from_json(json!({"code":qr.payload})))).await;
    assert!(parsed.errors.is_empty(), "{:?}", parsed.errors);
    assert_eq!(parsed.data.into_json().unwrap()["parsePairingQrCode"]["id"], a);

    let peer = |state: &plain_rs::runtime::Runtime, id| {
        plain_rs::infrastructure::db::chat_store::peers::get(&state.db, id).unwrap()
    };
    for accepted in [false, true] {
        let mut requests = local.events.subscribe();
        let mut progress = remote.events.subscribe();
        let started = b_api.execute(plain_graphql::Request::new(format!(
            "mutation{{pairPeer(peerId:\"{a}\",input:{{mode:CHAT}})}}"
        ))).await;
        assert!(started.errors.is_empty(), "{:?}", started.errors);
        let notice = tokio::time::timeout(std::time::Duration::from_secs(7), async {
            loop {
                let event = requests.recv().await.unwrap();
                if event.event_type == "PAIRING_REQUESTED" {
                    break plain_libs::serde_json::from_str::<plain_libs::serde_json::Value>(&event.payload).unwrap();
                }
            }
        }).await.unwrap();
        assert_eq!(notice["fromId"], b);
        assert_eq!(notice["fromIp"], "127.0.0.1");
        assert!(peer(&local, b).is_none() && peer(&remote, a).is_none());

        let code = tokio::time::timeout(std::time::Duration::from_secs(5), async {
            loop {
                let event = progress.recv().await.unwrap();
                assert_ne!(event.event_type, "PAIRING_FAILED", "{}", event.payload);
                if event.event_type == "PAIRING_STARTED" {
                    let payload: plain_libs::serde_json::Value = plain_libs::serde_json::from_str(&event.payload).unwrap();
                    break payload["verificationCode"].clone();
                }
            }
        }).await.unwrap();
        assert_eq!(notice["verificationCode"], code);
        assert_eq!(code.as_str().unwrap().len(), 8);
        let choice = format!("mutation{{respondToPairing(peerId:\"{b}\",accepted:{accepted})}}");
        let remote_choice = crate::graphql::executor::execute_graphql(
            &a_server.runtime_state().public, plain_graphql::Request::new(choice.clone()),
            crate::graphql::executor::RequestContext::remote(Some(a_server.runtime_state().clone())),
        ).await;
        assert!(!remote_choice.errors.is_empty());
        assert!(peer(&local, b).is_none() && peer(&remote, a).is_none());

        let result = a_api.execute(plain_graphql::Request::new(choice)).await;
        assert!(result.errors.is_empty(), "{:?}", result.errors);
        let outcome = tokio::time::timeout(std::time::Duration::from_secs(7), async {
            loop {
                let event = progress.recv().await.unwrap();
                if matches!(event.event_type, "PAIRING_FAILED" | "PAIRING_COMPLETED") {
                    break event;
                }
            }
        }).await.unwrap();
        if accepted {
            assert_eq!(outcome.event_type, "PAIRING_COMPLETED", "{}", outcome.payload);
            let local_peer = peer(&local, b).unwrap();
            let remote_peer = peer(&remote, a).unwrap();
            assert_eq!(local_peer.key, remote_peer.key);
            assert_eq!(local_peer.port, Some(ports[1]));
            assert_eq!(remote_peer.port, Some(ports[0]));
            let event = requests.try_recv().unwrap();
            assert_eq!(event.event_type, "PAIRING_COMPLETED");
            let payload: plain_libs::serde_json::Value = plain_libs::serde_json::from_str(&event.payload).unwrap();
            assert_eq!(payload["requestId"], qr.request_id);
        } else {
            assert_eq!(outcome.event_type, "PAIRING_FAILED");
            assert!(outcome.payload.contains("REJECTED"));
            assert!(peer(&local, b).is_none() && peer(&remote, a).is_none());
        }
    }
    a_server.shutdown().await;
    b_server.shutdown().await;
}
