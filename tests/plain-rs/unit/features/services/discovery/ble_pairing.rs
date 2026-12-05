use super::*;
use std::sync::Arc;
fn fixture(id: &str) -> (plain_libs::temporary::TempDir, crate::test_runtime::Core) {
    let dir = plain_libs::temporary::tempdir().unwrap();
    let prefs =
        Arc::new(crate::features::prefs::Prefs::load(&dir.path().join("prefs.json")).unwrap());
    let (key, _public) = plain_libs::crypto::ed25519_generate();
    prefs.set("client_id", id).unwrap();
    prefs
        .set(
            "signature_private_key",
            plain_libs::utils::base64::base64_encode(&key[..32]),
        )
        .unwrap();
    let server = crate::test_runtime::Core::start(
        dir.path(),
        &plain_libs::utils::base64::base64_encode(&[3; 32]),
        prefs,
    )
    .unwrap();
    (dir, server)
}
fn device() -> Device {
    Device {
        name: "Fixture".into(),
        port: 2443,
        device_type: crate::features::chat::enums::DeviceType::Phone,
        ips: vec![],
        aware_supported: false,
        remote_access: false,
    }
}
fn target(id: &str) -> Target {
    Target {
        device_id: id.into(),
        device_name: id.into(),
        device_ip: "spoofed".into(),
        device_port: 2443,
        device_public_key: plain_libs::utils::base64::base64_encode(
            &plain_libs::crypto::ed25519_generate().1,
        ),
    }
}
async fn idle(state: &CoreRuntime) {
    tokio::time::timeout(Duration::from_secs(3), async {
        loop {
            if state.ble_pairing.0.lock().unwrap().is_empty() {
                break;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap();
}
#[tokio::test]
async fn ble_initiator_signs_filters_notifications_commits_shared_key_and_closes_once() {
    let (_d, local) = fixture("706c6169-0001-8000-8000-000000000001");
    let (_r, remote) = fixture("706c6169-0001-8000-8000-000000000002");
    let state = local.runtime_state();
    let other = remote.runtime_state();
    let mut events = state.events.subscribe();
    let (generation, mut effects) = state.host.connect();
    let host = state.host.clone();
    let remote_state = other.clone();
    let local_state = state.clone();
    let driver = tokio::spawn(async move {
        let mut body = None;
        let mut step = 0;
        let mut notifications = std::collections::VecDeque::new();
        while let Some(effect) = effects.recv().await {
            let result = match effect["method"].as_str().unwrap() {
                "blePairConnect" => {
                    assert_eq!(effect["params"]["clientId"], "706c6169-0001-8000-8000-000000000002");
                    assert!(effect["params"].get("id").is_none());
                    assert_eq!(effect["params"].as_object().unwrap().len(), 2);
                    json!(true)
                }
                "blePairSend" => {
                    let packet = plain_libs::utils::base64::base64_decode(
                        effect["params"]["packet"].as_str().unwrap(),
                    );
                    let (metadata, body_bytes) =
                        crate::infrastructure::protocols::ble::nearby_parts(&packet).unwrap();
                    match Message::parse(std::str::from_utf8(body_bytes).unwrap()).unwrap() {
                        Message::PairRequest(payload) => {
                            assert_eq!(metadata, b"706c6169-0001-8000-8000-000000000001");
                            let request = crate::features::peers::pairing::protocol::PairingRequest {
                                to_id: "706c6169-0001-8000-8000-000000000002".into(),
                                target_public_key: plain_libs::utils::base64::base64_encode(
                                    &crate::features::prefs::security::signing_keypair(&remote_state.prefs).unwrap()[32..],
                                ),
                                from_id: "706c6169-0001-8000-8000-000000000001".into(),
                                from_ip: String::new(),
                                payload,
                            };
                            assert!(crate::features::peers::pairing::security::verify_request(
                                &request
                            ));
                            body = Some(request.clone());
                            pairing::receive_request(&remote_state.pairing, &request).unwrap();
                            remote_state
                                .pairing_runtime
                                .confirmations
                                .register(&remote_state, &request)
                                .unwrap();
                            let (response, _) = remote_state
                                .pairing_runtime
                                .confirmations
                                .respond(&remote_state, &request, true, device())
                                .unwrap();
                            notifications.push_back("malformed".into());
                            let crate::features::peers::pairing::protocol::PairingReply::Accept(
                                mut wrong,
                            ) = response.clone()
                            else {
                                panic!("Expected acceptance")
                            };
                            wrong.request_id = "unrelated".into();
                            notifications.push_back(Message::PairingAccept(wrong).wire().unwrap());
                            notifications.push_back(Message::from(response).wire().unwrap());
                        }
                        _ => panic!("Unexpected pairing wire message"),
                    }
                    json!(true)
                }
                "blePairWait" => {
                    assert_eq!(local_state.pairing.states()[0].1, "PAIRING");
                    assert!(effect["params"]["timeoutMs"].as_u64().unwrap() <= 1000);
                    step += 1;
                    let notification = notifications.pop_front().unwrap();
                    json!({"connected":true,"notification":notification})
                }
                "blePairClose" => {
                    assert!(body.is_some());
                    assert_eq!(step, 3);
                    host.reply(generation, json!({"id":effect["id"],"result":true}))
                        .unwrap();
                    break;
                }
                method => panic!("Unexpected method {method}"),
            };
            host.reply(generation, json!({"id":effect["id"],"result":result}))
                .unwrap();
        }
    });
    let mut remote_target = target("706c6169-0001-8000-8000-000000000002");
    remote_target.device_public_key = plain_libs::utils::base64::base64_encode(
        &crate::features::prefs::security::signing_keypair(&other.prefs).unwrap()[32..],
    );
    let first = start(&state, remote_target.clone(), device(), None).unwrap();
    assert_eq!(state.pairing.states()[0].1, "STARTING");
    let duplicate = start(&state, remote_target, device(), None).unwrap();
    assert_eq!(
        first["ticket"]["generation"],
        duplicate["ticket"]["generation"]
    );
    assert_eq!(first["ticket"]["deviceIp"], "");
    tokio::time::timeout(Duration::from_secs(3), driver)
        .await
        .unwrap()
        .unwrap();
    idle(&state).await;
    let local_peer = crate::infrastructure::db::chat_store::peers::get(&state.db, "706c6169-0001-8000-8000-000000000002")
        .unwrap()
        .unwrap();
    let remote_peer = crate::infrastructure::db::chat_store::peers::get(&other.db, "706c6169-0001-8000-8000-000000000001")
        .unwrap()
        .unwrap();
    assert_eq!(local_peer.key, remote_peer.key);
    assert!(local_peer.is_paired());
    assert!(state.pairing.tickets().is_empty());
    let started = events.recv().await.unwrap();
    assert_eq!(started.event_type, WS_PAIRING_STARTED);
    let notice: Value = plain_libs::serde_json::from_str(&started.payload).unwrap();
    assert_eq!(notice["verificationCode"].as_str().unwrap().len(), 8);
    assert_eq!(
        events.recv().await.unwrap().event_type,
        crate::features::chat::events::WS_PAIRING_COMPLETED
    );
    remote.shutdown().await;
    local.shutdown().await;
}
#[tokio::test]
async fn cancellation_interrupts_pending_connect_and_preserves_replacement_generation() {
    let (_dir, server) = fixture("706c6169-0001-8000-8000-000000000001");
    let state = server.runtime_state();
    let (generation, mut effects) = state.host.connect();
    let old = start(&state, target("706c6169-0001-8000-8000-000000000002"), device(), None).unwrap();
    let connect = effects.recv().await.unwrap();
    assert_eq!(connect["method"], "blePairConnect");
    let replacement =
        pairing::start(&state.prefs, &state.pairing, target("706c6169-0001-8000-8000-000000000002"), device()).unwrap();
    let close = tokio::time::timeout(Duration::from_secs(2), effects.recv())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(close["method"], "blePairClose");
    assert_eq!(close["params"]["generation"], old["ticket"]["generation"]);
    state
        .host
        .reply(generation, json!({"id":connect["id"],"result":true}))
        .unwrap();
    state
        .host
        .reply(generation, json!({"id":close["id"],"result":true}))
        .unwrap();
    idle(&state).await;
    assert_eq!(
        state.pairing.tickets()[0].generation,
        replacement["ticket"]["generation"].as_str().unwrap()
    );
    assert!(
        crate::infrastructure::db::chat_store::peers::get(&state.db, "706c6169-0001-8000-8000-000000000002")
            .unwrap()
            .is_none()
    );
    assert_eq!(
        state.pairing.tickets()[0].generation,
        replacement["ticket"]["generation"].as_str().unwrap()
    );
    server.shutdown().await;
}
#[tokio::test]
async fn capacity_and_actual_connect_refusal_release_only_their_ticket() {
    let (_dir, server) = fixture("706c6169-0001-8000-8000-000000000001");
    let state = server.runtime_state();
    let (generation, mut effects) = state.host.connect();
    start(&state, target("first"), device(), None).unwrap();
    start(&state, target("second"), device(), None).unwrap();
    assert!(
        start(&state, target("third"), device(), None)
            .unwrap()
            .is_null()
    );
    assert_eq!(state.pairing.tickets().len(), 2);
    for _ in 0..4 {
        let effect = tokio::time::timeout(Duration::from_secs(2), effects.recv())
            .await
            .unwrap()
            .unwrap();
        let result = match effect["method"].as_str().unwrap() {
            "blePairConnect" => false,
            "blePairClose" => true,
            _ => panic!(),
        };
        state
            .host
            .reply(generation, json!({"id":effect["id"],"result":result}))
            .unwrap();
    }
    idle(&state).await;
    assert!(state.pairing.tickets().is_empty());
    assert!(
        crate::infrastructure::db::chat_store::peers::all(&state.db)
            .unwrap()
            .is_empty()
    );
    server.shutdown().await;
}
