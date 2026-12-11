use super::*;

#[tokio::test]
async fn peer_targets_require_prefix_before_effects() {
    let dir = plain_libs::temporary::tempdir().unwrap();
    let server = server(dir.path());
    let state = server.runtime_state();
    let content = json!({"type":"MESSAGE","value":{"format":"PLAIN","items":[],"text":"fixture"}}).to_string();
    let source = execute(&server, format!(
        "mutation {{ sendChatItems(id:\"01933aa4-5400-7a00-8000-000000000011\",targets:[\"peer:local\"],content:{}) {{id}} }}", content_input(&content)
    )).await;
    let id = json!(source["sendChatItems"][0]["id"].as_str().unwrap());
    for raw in ["local", "fixture-peer", "unknown:id", "", "peer:", "channel:"] {
        let targets = json!(["peer:local", raw]);
        let documents = [
            format!("mutation {{ sendChatItems(id:\"01933aa4-5400-7a00-8000-000000000012\",targets:{targets},content:{}) {{id}} }}", content_input(&content)),
            format!("mutation {{ forwardChatItem(id:{id},targets:{targets}) {{id}} }}"),
            format!("mutation {{ sendChatItems(id:\"01933aa4-5400-7a00-8000-000000000013\",targets:{targets},content:{{share:{{shareId:\"missing\"}}}}) {{id}} }}"),
        ];
        for document in documents {
            let response = server.graphql_executor().execute(Request::new(&document)).await;
            assert!(!response.errors.is_empty(), "accepted {raw:?}: {document}");
            if !raw.is_empty() && raw != "peer:" && raw != "channel:" {
                assert!(response.errors.iter().any(|error| error.message.contains("Target must use peer:<id> or channel:<id>")), "{:?}", response.errors);
            }
            assert_eq!(state.db.get_all_chats().len(), 1, "partial send: {document}");
            assert!(state.db.share_list().unwrap().is_empty(), "partial share: {document}");
        }
    }
    let rows = execute(&server, "{ chatItems(query:\"peer:local\",offset:0,limit:10,sortBy:NEWEST_FIRST) {id toId} }".into()).await;
    assert_eq!(rows["chatItems"].as_array().unwrap().len(), 1);
    assert_eq!(rows["chatItems"][0]["toId"], "local");
    server.shutdown().await;
}

#[tokio::test]
async fn forwarding_a_note_preserves_the_source_and_returns_real_rows_per_target() {
    let dir = plain_libs::temporary::tempdir().unwrap();
    let server = server(dir.path());
    let state = server.runtime_state();
    let (signing, _) = plain_libs::crypto::ed25519_generate();
    state
        .prefs
        .set(
            "signature_private_key",
            plain_libs::utils::base64::base64_encode(&signing[..32]),
        )
        .unwrap();
    let result = execute(
        &server,
        r#"mutation { sendChatItems(id:"01933aa4-5400-7a00-8000-000000000014",targets:["peer:local"], content:{message:{text:"**unchanged**",format:MARKDOWN}}) {id} }"#.into(),
    ).await;
    let source = &result["sendChatItems"][0]["id"];
    let operation = |note: &str| {
        format!(
            r#"mutation {{ forwardChatItem(id:{source},targets:["peer:local","peer:unavailable"],note:{}) {{
            id toId status deliveryResults {{peerId error}} content {{... on ChatMessageContent {{text format items {{type}}}}}}
        }} }}"#,
            json!(note)
        )
    };

    state.db.with_conn(|db| db.execute_batch(
        "CREATE TRIGGER fixture_abort_note BEFORE INSERT ON chats
         WHEN instr(NEW.content,'abort note')>0 BEGIN SELECT RAISE(ABORT,'fixture note failure'); END;"
    )).unwrap();
    let failed = server
        .graphql_executor()
        .execute(Request::new(operation("abort note")))
        .await;
    assert!(
        failed
            .errors
            .iter()
            .any(|e| e.message.contains("fixture note failure"))
    );
    assert_eq!(state.db.get_all_chats().len(), 1, "no partial creation");
    state
        .db
        .with_conn(|db| db.execute_batch("DROP TRIGGER fixture_abort_note;"))
        .unwrap();

    let mut events = state.events.subscribe();
    let result = execute(&server, operation("  separate note  ")).await;
    let rows = result["forwardChatItem"].as_array().unwrap();
    assert_eq!(rows.len(), 4);
    for (offset, target, status) in [(0, "local", "SENT"), (2, "unavailable", "PENDING")] {
        assert_eq!(rows[offset]["content"]["text"], "**unchanged**");
        assert_eq!(rows[offset]["content"]["format"], "MARKDOWN");
        assert_eq!(rows[offset + 1]["content"]["text"], "separate note");
        assert_eq!(rows[offset + 1]["content"]["format"], "PLAIN");
        for row in &rows[offset..offset + 2] {
            assert_eq!(row["toId"], target);
            assert_eq!(row["status"], status);
            assert_ne!(&row["id"], source);
        }
        assert_ne!(rows[offset]["id"], rows[offset + 1]["id"]);
    }
    assert_eq!(rows[3]["deliveryResults"], json!([]));
    let note_id = &rows[3]["id"];
    tokio::time::timeout(std::time::Duration::from_secs(5), async {
        loop {
            let event = events.recv().await.unwrap();
            if event.event_type == plain_rs::features::chat::events::WS_MESSAGE_UPDATED {
                let payload: Value = plain_libs::serde_json::from_str(&event.payload).unwrap();
                if &payload[0]["id"] == note_id && payload[0]["status"] == "FAILED" {
                    break;
                }
            }
        }
    })
    .await
    .expect("failed delivery update in the target chat");
    let chat = execute(&server, r#"{ chatItems(query:"peer:unavailable",offset:0,limit:10,sortBy:NEWEST_FIRST) { id status deliveryResults {peerId error} } }"#.into()).await;
    let saved = chat["chatItems"].as_array().unwrap();
    assert_eq!(saved.len(), 2);
    for row in saved {
        assert_eq!(row["status"], "FAILED");
        assert_eq!(row["deliveryResults"][0]["peerId"], "unavailable");
        assert!(row["deliveryResults"][0]["error"].is_string());
    }
    // Retrying the independent note reuses its existing outbox ID and
    // doesn't re-forward the already successful original.
    let _ = execute(
        &server,
        format!("mutation {{ retryChatItem(id:{note_id}) {{id}} }}"),
    )
    .await;
    assert_eq!(state.db.get_all_chats().len(), 5);
    assert_eq!(
        plain_rs::infrastructure::db::chat_store::messages::get(
            &state.db,
            rows[0]["id"].as_str().unwrap()
        )
        .unwrap()
        .unwrap()
        .status,
        plain_rs::features::chat::enums::ChatStatus::Sent
    );

    let blank = execute(&server, operation("   ")).await;
    assert_eq!(blank["forwardChatItem"].as_array().unwrap().len(), 2);

    state
        .db
        .with_conn(|db| {
            db.execute_batch(
                "CREATE TRIGGER fixture_abort_delivery BEFORE UPDATE ON chats
         WHEN NEW.to_id='unavailable' AND instr(NEW.content,'outbox note')>0
         BEGIN SELECT RAISE(ABORT,'fixture delivery failure'); END;",
            )
        })
        .unwrap();
    let committed = execute(&server, operation("outbox note")).await;
    let rows = committed["forwardChatItem"].as_array().unwrap();
    assert_eq!(
        rows.len(),
        4,
        "after commit, return the durable outbox records"
    );
    assert_eq!(rows[0]["status"], "SENT");
    assert_eq!(rows[1]["status"], "SENT");
    assert_eq!(rows[2]["status"], "PENDING");
    assert_eq!(
        rows[3]["status"], "PENDING",
        "don't misreport an ambiguous delivery"
    );
    assert_eq!(state.db.get_all_chats().len(), 11);
    server.shutdown().await;
}

#[tokio::test]
async fn forwarding_delivers_the_original_then_the_note_in_two_peer_messages() {
    use plain_rs::features::chat::enums::{DeviceType, PeerStatus};
    use plain_rs::features::services::peers::ble_transport;
    use plain_rs::infrastructure::db::{
        DPeer,
        chat_store::{SaveMode, peers},
    };

    let dir = plain_libs::temporary::tempdir().unwrap();
    let server = server(dir.path());
    let state = server.runtime_state();
    let (signing, public) = plain_libs::crypto::ed25519_generate();
    let base64 = plain_libs::utils::base64::base64_encode;
    state
        .prefs
        .set("signature_private_key", base64(&signing[..32]))
        .unwrap();
    let mut peer = DPeer::new("peer", "Recipient", "", Some(443), DeviceType::Phone);
    let key = [7; 32];
    peer.status = PeerStatus::Paired;
    peer.public_key = base64(&public);
    peer.key = base64(&key);
    peers::save(&state.db, &[peer], SaveMode::Insert).unwrap();
    let original = plain_rs::features::chat::messages::message_lifecycle::create(
        &state.db,
        "local",
        "",
        r#"{"type":"MESSAGE","value":{"format":"MARKDOWN","items":[],"text":"**original**"}}"#,
    )
    .unwrap();

    let (generation, mut requests) = crate::test_support::HostRequests::connect(&state.host);
    let (host, ble) = (state.host.clone(), state.ble_transport.clone());
    let (sent, mut received) = tokio::sync::mpsc::unbounded_channel();
    let (release, gate) = tokio::sync::oneshot::channel();
    let responder = tokio::spawn(async move {
        gate.await.unwrap();
        while let Some(request) = requests.recv().await {
            let result = match request["method"].as_str().unwrap() {
                "peerTransportCapabilities" => json!(["BLE"]),
                "bleHttpExchange" => {
                    let wire = ble_transport::test_peer_wire(&ble, &request["params"], &key);
                    let message: Value = plain_libs::serde_json::from_str(&wire).unwrap();
                    assert_eq!(
                        message["query"],
                        plain_rs::infrastructure::transport::contract::CREATE_CHAT_ITEM
                    );
                    sent.send(message["variables"]["content"].clone()).unwrap();
                    ble_transport::test_reply(
                        &ble,
                        &request["params"],
                        json!({"data":{"createChatItem":{"id":"01933aa4-5400-7a00-8000-000000000013"}}}),
                        &key,
                    )
                }
                _ => Value::Null,
            };
            host.reply(generation, json!({"id":request["id"],"result":result}))
                .unwrap();
        }
    });
    let result = tokio::time::timeout(std::time::Duration::from_secs(5), execute(&server, format!(
        r#"mutation {{ forwardChatItem(id:{},targets:["peer:peer"],note:"attached note") {{ id status }} }}"#,
        json!(original.id),
    ))).await.expect("forward returns before the peer responds");
    let rows = result["forwardChatItem"].as_array().unwrap();
    assert_eq!(rows.len(), 2);
    assert!(rows.iter().all(|row| row["status"] == "PENDING"));
    release.send(()).unwrap();
    assert_eq!(
        tokio::time::timeout(std::time::Duration::from_secs(5), received.recv())
            .await
            .unwrap()
            .unwrap()["message"]["text"],
        "**original**"
    );
    let note = tokio::time::timeout(std::time::Duration::from_secs(5), received.recv())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        note,
        json!({"message":{"text":"attached note","format":"PLAIN","items":[]}})
    );
    assert!(received.try_recv().is_err());
    server.shutdown().await;
    responder.abort();
}
