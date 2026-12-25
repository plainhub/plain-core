use super::*;
use crate::infrastructure::db::chat_store::peers;
use plain_libs::serde_json::json;
use std::sync::Arc;

#[tokio::test]
async fn shared_capabilities_use_current_host_facts_and_reject_invalid_receipts() {
    let host = Arc::new(crate::infrastructure::host::bridge::Host::default());
    assert!(capabilities(&host).await.unwrap().is_empty());
    let (generation, mut requests) = host.connect();
    for (facts, expected) in [
        (
            json!(["BLE", "AWARE"]),
            Some(vec![TransportType::Ble, TransportType::Aware]),
        ),
        (json!([]), Some(vec![])),
        (json!({"bleReady":true}), None),
    ] {
        let reader = host.clone();
        let task = tokio::spawn(async move { capabilities(&reader).await });
        let request = requests.recv().await.unwrap();
        assert_eq!(request["method"], "peerTransportCapabilities");
        host.reply(generation, json!({"id":request["id"],"result":facts}))
            .unwrap();
        match expected {
            Some(expected) => assert_eq!(task.await.unwrap().unwrap(), expected),
            None => assert!(task.await.unwrap().is_err()),
        }
        assert!(requests.try_recv().is_err());
    }
    host.disconnect(generation);
    assert!(capabilities(&host).await.unwrap().is_empty());
}

fn peer() -> DPeer {
    let mut p = DPeer::new(
        "fixture",
        "fixture",
        "",
        Some(443),
        crate::features::chat::enums::DeviceType::Phone,
    );
    p.key = plain_libs::utils::base64::base64_encode(&[7; 32]);
    p
}
fn test_request() -> String {
    crate::infrastructure::transport::contract::peer_request("{ __typename }", json!({})).unwrap()
}
fn state() -> (
    plain_libs::temporary::TempDir,
    crate::test_runtime::Core,
    CoreRuntime,
) {
    let dir = plain_libs::temporary::tempdir().unwrap();
    let prefs =
        Arc::new(crate::features::prefs::Prefs::load(&dir.path().join("system.json")).unwrap());
    let server = crate::test_runtime::Core::start(
        dir.path(),
        &plain_libs::utils::base64::base64_encode(&[1; 32]),
        prefs,
    )
    .unwrap();
    let state = server.runtime_state();
    peers::save(
        &state.db,
        &[peer()],
        crate::infrastructure::db::chat_store::SaveMode::Insert,
    )
    .unwrap();
    (dir, server, state)
}

#[tokio::test]
async fn authenticated_reply_accepts_discovery_refresh_and_rejects_revoked_pairing() {
    for change in ["address", "key", "public_key", "status", "removed"] {
        let (_dir, server, state) = state();
        let host = state.host.clone();
        let (generation, mut requests) = crate::test_support::HostRequests::connect(&host);
        let sender = state.clone();
        let call =
            tokio::spawn(
                async move { send(&sender, &peer(), "", &[7; 32], &test_request()).await },
            );
        let caps = requests.recv().await.unwrap();
        host.reply(generation, json!({"id":caps["id"],"result":["BLE"]}))
            .unwrap();
        let exchange = requests.recv().await.unwrap();
        assert_eq!(exchange["method"], "bleHttpExchange");
        let exchange_request = state.ble_transport.request_for_test(&exchange["params"]);
        assert_eq!(exchange_request.target, "/peer_graphql");
        let body = exchange_request.body;
        let mut changed = peer();
        match change {
            "address" => {
                changed.ip = "192.0.2.9".into();
                changed.port = Some(2443);
                changed.name = "Refreshed name".into();
            }
            "key" => changed.key = plain_libs::utils::base64::base64_encode(&[9; 32]),
            "public_key" => changed.public_key = plain_libs::utils::base64::base64_encode(&[58; 32]),
            "status" => changed.status = crate::features::chat::enums::PeerStatus::Paired,
            "removed" => {}
            _ => unreachable!(),
        }
        if change == "removed" {
            peers::delete(&state.db, &[changed.id.clone()]).unwrap();
        } else {
            peers::save(
                &state.db,
                &[changed],
                crate::infrastructure::db::chat_store::SaveMode::Update,
            )
            .unwrap();
        }
        let bytes = crate::infrastructure::transport::http_response::Context::new(&body)
            .encrypt(&[7; 32], br#"{"data":{"message":true}}"#)
            .unwrap();
        let reply = state.ble_transport.reply_for_test(
            &exchange["params"],
            crate::features::services::peers::ble_transport::test_response(200, &bytes).unwrap(),
        );
        host.reply(generation, json!({"id":exchange["id"],"result":reply}))
            .unwrap();
        let result = call.await.unwrap();
        if change == "address" {
            assert_eq!(result.unwrap()["data"]["message"], true);
        } else {
            assert_eq!(
                result.unwrap_err(),
                if change == "removed" {
                    "Peer removed"
                } else {
                    "Peer changed"
                }
            );
        }
        assert!(state.transport.active().is_empty());
        host.disconnect(generation);
        server.shutdown().await;
    }
}
#[tokio::test]
async fn rust_falls_back_from_unavailable_socket_and_authenticates_raw_ble_business_errors() {
    const QUERY: &str = "{ __typename }";
    let (_dir, server, state) = state();
    let host = state.host.clone();
    let (generation, mut receiver) = crate::test_support::HostRequests::connect(&host);
    let ble = state.ble_transport.clone();
    let expected_client_id = state.native_client_id().unwrap();
    let sender_public = crate::features::prefs::security::get_entry(&state.prefs, "signature_public_key")
        .unwrap().unwrap().as_str().unwrap().to_owned();
    let recipient = peer().id;
    let responder = tokio::spawn(async move {
        while let Some(request) = receiver.recv().await {
            let response = match request["method"].as_str().unwrap() {
                "systemCapabilities" => json!({"id":request["id"],"result":["WIFI_AWARE"]}),
                "peerTransportCapabilities" => json!({"id":request["id"],"result":["BLE","AWARE"]}),
                "peerStartAware" | "peerStopAware" => {
                    json!({"id":request["id"],"result":true})
                }
                "peerTransportSocketOpen" => {
                    let params = request["params"].as_object().unwrap();
                    assert_eq!(params.len(), 2);
                    assert!(
                        params
                            .get("peerId")
                            .and_then(plain_libs::serde_json::Value::as_str)
                            .is_some()
                    );
                    assert!(params.contains_key("token"));

                    json!({"id":request["id"],"error":"SDK network unavailable"})
                }
                "peerTransportSocketClose" | "peerTransportSocketCloseAll" => {
                    json!({"id":request["id"],"result":true})
                }
                "bleHttpExchange" => {
                    let exchange_request = ble.request_for_test(&request["params"]);
                    assert_eq!(exchange_request.target, "/peer_graphql");
                    let client_id = std::str::from_utf8(exchange_request.header_value("c-id").unwrap()).unwrap().to_owned();
                    let channel_id = std::str::from_utf8(exchange_request.header_value("c-cid").unwrap_or_default()).unwrap().to_owned();
                    let body = exchange_request.body;
                    assert_eq!(client_id, expected_client_id);
                    assert_eq!(channel_id, "channel");
                    let (plain, response_key) = crate::features::services::peers::ble_transport::test_channel_wire(
                        &body, &[7; 32], &channel_id, &recipient, &sender_public,
                    );
                    let payload: plain_libs::serde_json::Value =
                        plain_libs::serde_json::from_str(&plain).unwrap();
                    assert_eq!(payload["query"], QUERY);
                    let bytes =
                        crate::infrastructure::transport::http_response::Context::new(&body)
                            .encrypt(
                                &response_key,
                                br#"{"errors":[{"message":"business rejection"}]}"#,
                            )
                            .unwrap();
                    json!({"id":request["id"],"result":ble.reply_for_test(&request["params"],crate::features::services::peers::ble_transport::test_response(200,&bytes).unwrap())})
                }
                _ => panic!("{request}"),
            };
            host.reply(generation, response).unwrap();
        }
    });
    let request = crate::infrastructure::transport::contract::peer_request(
        QUERY, json!({}),
    ).unwrap();
    let response = send(&state, &peer(), "channel", &plain_libs::crypto::hpke::public_key(&[7; 32]), &request)
        .await
        .unwrap();
    assert_eq!(response["errors"][0]["message"], "business rejection");
    assert!(state.transport.active().is_empty());
    server.shutdown().await;
    state.host.disconnect(generation);
    responder.abort();
}
#[tokio::test]
async fn cancel_releases_route_and_malformed_raw_ble_response_is_terminal() {
    let (_dir, server, state) = state();
    let host = state.host.clone();
    let (generation, mut receiver) = crate::test_support::HostRequests::connect(&host);
    let request_state = state.clone();
    let call =
        tokio::spawn(async move { send(&request_state, &peer(), "", &[7; 32], &test_request()).await });
    let caps = receiver.recv().await.unwrap();
    host.reply(generation, json!({"id":caps["id"],"result":["BLE"]}))
        .unwrap();
    let _exchange = receiver.recv().await.unwrap();
    call.abort();
    assert!(call.await.unwrap_err().is_cancelled());
    assert!(state.transport.active().is_empty());
    let request_state = state.clone();
    let call =
        tokio::spawn(async move { send(&request_state, &peer(), "", &[7; 32], &test_request()).await });
    let caps = receiver.recv().await.unwrap();
    host.reply(generation, json!({"id":caps["id"],"result":["BLE"]}))
        .unwrap();
    let exchange = receiver.recv().await.unwrap();
    host.reply(
        generation,
        json!({"id":exchange["id"],"result":state.ble_transport.reply_for_test(&exchange["params"], b"malformed response".to_vec())}),
    )
    .unwrap();
    assert!(call.await.unwrap().is_err());
    assert!(state.transport.active().is_empty());
    host.disconnect(generation);
    server.shutdown().await;
}

#[tokio::test]
async fn chat_transport_limits_are_shared_and_ble_does_not_hold_a_lan_slot() {
    let (_dir, server, state) = state();
    let lanes = &state.chat_lanes;
    let lan = lanes.lane(TransportType::Lan).unwrap();
    let ble = lanes.lane(TransportType::Ble).unwrap();
    let _ble = ble.try_acquire().unwrap();
    assert!(ble.try_acquire().is_err());
    let _lan1 = lan.try_acquire().unwrap();
    let _lan2 = lan.try_acquire().unwrap();
    let _lan3 = lan.try_acquire().unwrap();
    assert!(state.clone().chat_lanes.lane(TransportType::Lan).unwrap().try_acquire().is_err());
    drop(_lan1);
    assert!(lan.try_acquire().is_ok());
    server.shutdown().await;
}

#[tokio::test]
async fn queued_ble_chat_does_not_sign_or_send_until_its_slot_opens() {
    let (_dir, server, state) = state();
    let first = peer();
    let mut second = peer();
    second.id = "second-fixture".into();
    peers::save(&state.db, &[second.clone()], crate::infrastructure::db::chat_store::SaveMode::Insert).unwrap();
    let (generation, mut requests) = crate::test_support::HostRequests::connect(&state.host);
    let signed = std::sync::atomic::AtomicUsize::new(0);
    let actor = state.native_client_id().unwrap();
    let signing_key = crate::features::prefs::security::signing_keypair(&state.prefs).unwrap();
    let dispatch = |peer| PeerDispatch { peer, client_id: &actor, channel_id: "", key: &[7; 32], signing_key: &signing_key, };
    let first_dispatch = dispatch(&first);
    let second_dispatch = dispatch(&second);
    let mut a = std::pin::pin!(send_chat(&state, &first_dispatch, || crate::infrastructure::transport::contract::chat_item_request("01933aa4-5400-7a00-8000-000000000013", r#"{"type":"MESSAGE","value":{"text":"first","format":"PLAIN","items":[]}}"#), Attempt::Automatic));
    let mut b = std::pin::pin!(send_chat(&state, &second_dispatch, || {
        signed.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        crate::infrastructure::transport::contract::chat_item_request("01933aa4-5400-7a00-8000-000000000013", r#"{"type":"MESSAGE","value":{"text":"second","format":"PLAIN","items":[]}}"#)
    }, Attempt::Automatic));
    macro_rules! pending {
        ($send:ident) => {
            std::future::poll_fn(|cx| {
                assert!($send.as_mut().poll(cx).is_pending());
                std::task::Poll::Ready(())
            }).await
        };
    }
    pending!(a);
    let caps = requests.try_recv().unwrap();
    state.host.reply(generation, json!({"id":caps["id"],"result":["BLE"]})).unwrap();
    pending!(a);
    let first_exchange = requests.try_recv().unwrap();
    assert_eq!(first_exchange["method"], "bleHttpExchange");

    pending!(b);
    let caps = requests.try_recv().unwrap();
    state.host.reply(generation, json!({"id":caps["id"],"result":["BLE"]})).unwrap();
    pending!(b);
    assert!(requests.try_recv().is_err());
    assert_eq!(signed.load(std::sync::atomic::Ordering::SeqCst), 0);

    let reply_ble = |exchange: &Value| {
        let exchange_request = state.ble_transport.request_for_test(&exchange["params"]);
        assert_eq!(exchange_request.target, "/peer_graphql");
        let body = exchange_request.body;
        let encrypted = crate::infrastructure::transport::http_response::Context::new(&body)
            .encrypt(&[7; 32], br#"{"data":{"createChatItem":{"id":"01933aa4-5400-7a00-8000-000000000013"}}}"#).unwrap();
        let reply = state.ble_transport.reply_for_test(&exchange["params"], crate::features::services::peers::ble_transport::test_response(200, &encrypted).unwrap());
        state.host.reply(generation, json!({"id":exchange["id"],"result":reply})).unwrap();
    };
    reply_ble(&first_exchange);
    assert!(a.await.is_ok());
    pending!(b);
    let second_exchange = requests.try_recv().unwrap();
    assert_eq!(second_exchange["method"], "bleHttpExchange");
    assert_eq!(signed.load(std::sync::atomic::Ordering::SeqCst), 1);
    reply_ble(&second_exchange);
    assert!(b.await.is_ok());
    state.host.disconnect(generation);
    server.shutdown().await;
}


#[tokio::test]
async fn duplex_association_is_confirmed_only_after_authenticated_response() {
    for valid in [true, false] {
        let (_dir, server, state) = state();
        let mut paired = peer();
        paired.status = crate::features::chat::enums::PeerStatus::Paired;
        peers::save(&state.db, &[paired.clone()], crate::infrastructure::db::chat_store::SaveMode::Update).unwrap();
        let host = state.host.clone();
        let (generation, mut requests) = crate::test_support::HostRequests::connect(&host);
        let sender = state.clone();
        let task = tokio::spawn(async move { send(&sender, &paired, "", &[7;32], &test_request()).await });
        let caps = requests.recv().await.unwrap();
        host.reply(generation, json!({"id":caps["id"],"result":["BLE"]})).unwrap();
        let exchange = requests.recv().await.unwrap();
        let request = state.ble_transport.request_for_test(&exchange["params"]);
        let bytes = if valid {
            crate::infrastructure::transport::http_response::Context::new(&request.body)
                .encrypt(&[7;32], br#"{"data":{"__typename":"Query"}}"#).unwrap()
        } else { vec![3;64] };
        let response = crate::features::services::peers::ble_transport::test_response(200, &bytes).unwrap();
        host.reply(generation, json!({"id":exchange["id"],"result":{
            "response":plain_libs::utils::base64::base64_encode(&response), "connectionId":"live-fixture",
        }})).unwrap();
        if valid {
            let confirm = requests.recv().await.unwrap();
            assert_eq!(confirm["method"],"bleHttpExchange");
            assert_eq!(confirm["params"],json!({"clientId":"fixture","request":"","confirmConnection":"live-fixture"}));
            host.reply(generation, json!({"id":confirm["id"],"result":{"response":""}})).unwrap();
            assert!(task.await.unwrap().is_ok());
        } else {
            assert!(task.await.unwrap().is_err());
            assert!(requests.try_recv().is_err());
        }
        host.disconnect(generation);
        server.shutdown().await;
    }
}
