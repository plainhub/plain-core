#![cfg(feature = "http_transport")]

use plain_libs::serde_json::Value;
use plain_libs::serde_json::json;
use plain_rs::features::services::chat::chat_delivery::*;
use plain_rs::infrastructure::db::DPeer;
use std::sync::Arc;

#[tokio::test]
async fn explicit_message_retry_root_probes_open_transport_and_sends_original_row_once() {
    use plain_rs::features::chat::enums::{ChatStatus, PeerStatus};
    use plain_rs::infrastructure::transport::router::{Outcome, TransportType};
    use std::sync::atomic::{AtomicUsize, Ordering};
    let dir = plain_libs::temporary::tempdir().unwrap();
    let prefs =
        Arc::new(plain_rs::features::prefs::Prefs::load(&dir.path().join("system.json")).unwrap());
    prefs
        .set("client_id", "706c6169-1ac2-825a-8c79-0951ec181d4a")
        .unwrap();
    let server = crate::server::ContentServer::start(
        dir.path(),
        &plain_libs::utils::base64::base64_encode(&[1; 32]),
        prefs,
    )
    .unwrap();
    let state = server.runtime_state();
    let mut peer = DPeer::new(
        "fixture",
        "fixture",
        "",
        Some(443),
        plain_rs::features::chat::enums::DeviceType::Phone,
    );
    peer.key = plain_libs::utils::base64::base64_encode(&[7; 32]);
    peer.status = PeerStatus::Paired;
    plain_rs::infrastructure::db::chat_store::peers::save(
        &state.db,
        &[peer.clone()],
        plain_rs::infrastructure::db::chat_store::SaveMode::Insert,
    )
    .unwrap();
    let content = json!({"type":"MESSAGE","value":{"format":"PLAIN","items":[],"text":"explicit retry fixture"}}).to_string();
    let mut original = plain_rs::infrastructure::db::DChat::new("me", "fixture", "", &content);
    original.id = "retry-native".into();
    original.status = ChatStatus::Failed;
    state.db.insert_chat(&original).unwrap();
    for _ in 0..2 {
        let ticket = state
            .transport
            .begin(&peer, &[TransportType::Ble])
            .unwrap()
            .ticket
            .unwrap();
        state
            .transport
            .finish(
                &ticket,
                Outcome::Unavailable {
                    error: "offline".into(),
                },
            )
            .unwrap();
    }
    let (generation, mut requests) = crate::test_support::HostRequests::connect(&state.host);
    let host = state.host.clone();
    let ble = state.ble_transport.clone();
    let exchanges = Arc::new(AtomicUsize::new(0));
    let count = exchanges.clone();
    let expected = json!({"message":{"format":"PLAIN","items":[],"text":"explicit retry fixture"}});
    let expected_id = original.id.clone();
    let responder = tokio::spawn(async move {
        while let Some(request) = requests.recv().await {
            let result = match request["method"].as_str().unwrap() {
                "peerTransportCapabilities" => json!(["BLE"]),
                "bleHttpExchange" => {
                    let wire = plain_rs::features::services::peers::ble_transport::test_peer_wire(
                        &ble,
                        &request["params"],
                        &[7; 32],
                    );
                    let document: Value = plain_libs::serde_json::from_str(&wire).unwrap();
                    assert_eq!(
                        document["query"],
                        plain_rs::infrastructure::transport::contract::CREATE_CHAT_ITEM
                    );
                    assert_eq!(document["variables"]["content"], expected);
                    assert_eq!(document["variables"]["id"], expected_id);
                    assert!(document.get("messageId").is_none());
                    count.fetch_add(1, Ordering::SeqCst);
                    plain_rs::features::services::peers::ble_transport::test_reply(
                        &ble,
                        &request["params"],
                        json!({"data":{"createChatItem":{"id":"01933aa4-5400-7a00-8000-000000000013"}}}),
                        &[7; 32],
                    )
                }
                "peerTransportSocketCloseAll" => json!(true),
                _ => panic!("{request}"),
            };
            host.reply(generation, json!({"id":request["id"],"result":result}))
                .unwrap();
        }
    });
    let automatic = deliver(&state, &original.id).await.unwrap().chat.unwrap();
    assert_eq!(automatic.status, ChatStatus::Failed);
    assert!(automatic.status_data.as_deref().is_some_and(|value| {
        value.contains("All peer transports unavailable or temporarily blocked")
    }));
    assert_eq!(exchanges.load(Ordering::SeqCst), 0);
    assert!(
        state
            .transport
            .begin(&peer, &[TransportType::Ble])
            .unwrap()
            .ticket
            .is_none()
    );
    let native = server.native_graphql().unwrap();
    let response = native
        .execute(plain_graphql::Request::new(
            r#"mutation{retryChatItem(id:"retry-native"){id}}"#,
        ))
        .await;
    assert!(response.errors.is_empty(), "{:?}", response.errors);
    assert_eq!(
        response.data.into_json().unwrap()["retryChatItem"]["id"],
        original.id
    );
    let sent = tokio::time::timeout(std::time::Duration::from_secs(5), async {
        loop {
            let row =
                plain_rs::infrastructure::db::chat_store::messages::get(&state.db, &original.id)
                    .unwrap()
                    .unwrap();
            if row.status == ChatStatus::Sent {
                break row;
            }
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap();
    assert_eq!(sent.id, original.id);
    assert_eq!(sent.content, content);
    assert_eq!(exchanges.load(Ordering::SeqCst), 1);
    let recovered = state
        .transport
        .begin(&peer, &[TransportType::Ble])
        .unwrap()
        .ticket
        .unwrap();
    state.transport.abort(&recovered);
    state.host.disconnect(generation);
    responder.abort();
    server.shutdown().await;
}
