use crate::server::ContentServer;
use plain_graphql::Request;
use plain_libs::serde_json::{Value, json};
use std::sync::Arc;

fn server(dir: &std::path::Path) -> ContentServer {
    let prefs = Arc::new(plain_rs::features::prefs::Prefs::load(&dir.join("prefs.json")).unwrap());
    ContentServer::start(
        &dir,
        &plain_libs::utils::base64::base64_encode(&[7; 32]),
        prefs,
    )
    .unwrap()
}
async fn execute(server: &ContentServer, document: String) -> Value {
    let result = server
        .graphql_executor()
        .execute(Request::new(document))
        .await;
    assert!(result.errors.is_empty(), "{:?}", result.errors);
    result.data.into_json().unwrap()
}
#[tokio::test]
async fn local_messages_edit_forward_and_clear_through_native_executor() {
    let dir = plain_libs::temporary::tempdir().unwrap();
    let server = server(dir.path());
    let state = server.runtime_state();
    let mut events = state.events.subscribe();
    let result = execute(
        &server,
        r#"mutation { sendChatItems(id:"01933aa4-5400-7a00-8000-000000000005",targets:["peer:local"], content:{message:{text:"original"}}) {id status content { ... on ChatMessageContent { __typename text format items { type attachment { id uri fileName size width height durationMs summary } } } ... on ChatShareContent { __typename shareId urlToken peerInfo { id ip port } name itemCount totalSize expiresAt } }} }"#
            .into(),
    )
    .await;
    let id = result["sendChatItems"][0]["id"].as_str().unwrap();
    assert_eq!(result["sendChatItems"][0]["status"], "SENT");
    assert_eq!(
        events.recv().await.unwrap().event_type,
        plain_rs::features::chat::events::WS_MESSAGE_CREATED
    );
    let update = format!(
        r#"mutation {{ updateChatItem(id:{}, content:{{message:{{text:"edited",format:MARKDOWN,items:[]}}}}) {{id createdAt updatedAt content {{ ... on ChatMessageContent {{ text format }} }} }} }}"#,
        json!(id),
    );
    let edited = execute(&server, update.clone()).await;
    assert_eq!(edited["updateChatItem"]["id"], id);
    assert_eq!(edited["updateChatItem"]["content"], json!({"text":"edited", "format":"MARKDOWN"}));
    assert_eq!(
        events.try_recv().unwrap().event_type,
        plain_rs::features::chat::events::WS_MESSAGE_UPDATED,
    );
    assert_eq!(execute(&server, update).await, edited);
    assert!(events.try_recv().is_err());
    execute(
        &server,
        format!(
            r#"mutation {{ forwardChatItem(id:{}, targets:["peer:local"]) {{id status}} }}"#,
            json!(id)
        ),
    )
    .await;
    let rows = execute(&server, r#"{ chatItems(query:"peer:local text:edited", offset:0, limit:20, sortBy:NEWEST_FIRST) {id} chatCount(query:"peer:local") chatConversations {id chat {id}} }"#.into()).await;
    assert_eq!(rows["chatCount"], 2);
    assert_eq!(rows["chatItems"].as_array().unwrap().len(), 2);
    assert_eq!(rows["chatConversations"][0]["id"], "local");
    let unrelated = plain_rs::features::chat::messages::message_lifecycle::create(
        &state.db,
        "unrelated-peer",
        "",
        r#"{"type":"MESSAGE","value":{"format":"PLAIN","items":[],"text":"keep"}}"#,
    )
    .unwrap();
    for query in crate::test_support::BLANK_QUERY_INPUTS {
        let response = server.graphql_executor().execute(Request::new(format!(
            "mutation {{ deleteChatItems(query:{}) {{ affectedCount }} }}", json!(query)
        ))).await;
        assert_eq!(response.errors.len(), 1, "{query:?}");
        assert_eq!(response.errors[0].message, "explicit query required");
        assert_eq!(state.db.get_all_chats().len(), 3);
    }
    for query in ["unknown:value", "text:edited"] {
        let result = execute(
            &server,
            format!(
                "mutation {{ deleteChatItems(query:{}) {{affectedCount}} }}",
                json!(query)
            ),
        )
        .await;
        assert_eq!(result["deleteChatItems"]["affectedCount"], 0);
        assert_eq!(state.db.get_all_chats().len(), 3);
    }
    let cleared = execute(
        &server,
        r#"mutation { deleteChatItems(query:"peer:=local") {affectedCount} }"#.into(),
    )
    .await;
    assert_eq!(cleared["deleteChatItems"]["affectedCount"], 2);
    let remaining = state.db.get_all_chats();
    assert_eq!(remaining.len(), 1);
    assert_eq!(remaining[0].id, unrelated.id);
    server.shutdown().await;
}
#[tokio::test]
async fn update_chat_item_replaces_attachments_and_rejects_invalid_changes() {
    use plain_rs::infrastructure::db::DChat;
    let dir = plain_libs::temporary::tempdir().unwrap();
    let server = server(dir.path());
    let state = server.runtime_state();
    let source = dir.path().join("update.txt");
    std::fs::write(&source, b"fixture").unwrap();
    let store = plain_rs::features::files::app_files::FileStore::new(state.db.clone(), dir.path().into());
    let file = store.import(source, "update.txt".into(), "text/plain".into(), false).await.unwrap();
    let fid = format!("fid:{}", file.real_path.rsplit('/').next().unwrap());
    let seed = execute(&server, r#"mutation { sendChatItems(id:"01933aa4-5400-7a00-8000-000000000006",targets:["peer:local"], content:{message:{text:"before"}}) {id} }"#.into()).await;
    let id = seed["sendChatItems"][0]["id"].as_str().unwrap();

    let document = "mutation($id: ID!, $content: ChatContentInput!) { updateChatItem(id:$id,content:$content) { id content { ... on ChatMessageContent { text items { type attachment { uri } } } } } }";
    let request = |id: &str, content: Value| Request::new(document).variables(
        plain_graphql::Variables::from_json(json!({"id":id,"content":content})),
    );
    let content = json!({"message":{"text":"after","items":[{"type":"FILE","attachment":{"id":"fixture","uri":fid,"size":7}}]}});
    let result = server.graphql_executor().execute(request(id, content)).await;
    assert!(result.errors.is_empty(), "{:?}", result.errors);
    assert_eq!(result.data.into_json().unwrap()["updateChatItem"]["content"]["items"][0]["attachment"]["uri"], fid);
    store.release(file.id.clone()).await.unwrap();
    assert_eq!(state.db.app_file_get(&file.id).unwrap().unwrap().ref_count, 1);

    let received = DChat::new("other-device", "me", "", r#"{"type":"MESSAGE","value":{"text":"received","format":"PLAIN","items":[]}}"#);
    state.db.insert_chat(&received).unwrap();
    let mut events = state.events.subscribe();
    for (id, content, error) in [
        (id, json!({"message":{"text":" "}}), "Chat message requires text or an attachment"),
        (id, json!({"share":{"shareId":"share"}}), "Only chat messages can be updated"),
        (id, json!({"message":{"text":"after","items":[{"type":"FILE","attachment":{"id":"fixture","uri":"fid:missing","size":7}}]}}), "Unknown app file reference"),
        (received.id.as_str(), json!({"message":{"text":"not permitted"}}), "Only messages sent by this device can be updated"),
    ] {
        let result = server.graphql_executor().execute(request(id, content)).await;
        assert_eq!(result.errors.len(), 1);
        assert!(result.errors[0].message.contains(error), "{:?}", result.errors);
    }
    assert!(events.try_recv().is_err());
    assert_eq!(state.db.app_file_get(&file.id).unwrap().unwrap().ref_count, 1);
    let result = server.graphql_executor().execute(request(id, json!({"message":{"text":"after","items":[]}}))).await;
    assert!(result.errors.is_empty(), "{:?}", result.errors);
    assert_eq!(result.data.into_json().unwrap()["updateChatItem"]["content"]["items"], json!([]));
    assert!(state.db.app_file_get(&file.id).unwrap().is_none());
    server.shutdown().await;
}

#[tokio::test]
async fn prepared_files_retain_metadata_and_message_owners_after_import_cleanup() {
    let dir = plain_libs::temporary::tempdir().unwrap();
    let server = server(dir.path());
    let state = server.runtime_state();
    let source = dir.path().join("fixture.txt");
    std::fs::write(&source, b"abc").unwrap();
    let store =
        plain_rs::features::files::app_files::FileStore::new(state.db.clone(), dir.path().into());
    let file = store
        .import(source, "fixture.txt".into(), "text/plain".into(), false)
        .await
        .unwrap();
    let suffix = file.real_path.rsplit('/').next().unwrap();
    let content = json!({"type":"MESSAGE","value":{"format":"PLAIN","items":[{"type":"FILE","attachment":{"id":"attachment","uri":format!("fid:{suffix}"),"size":3,"fileName":"fixture.txt","width":12,"height":34,"durationMs":56,"summary":""}}]}}).to_string();
    let first = execute(
        &server,
        format!(
            r#"mutation {{ sendChatItems(id:"01933aa4-5400-7a00-8000-000000000007",targets:["peer:local"], content:{}) {{id content {{ ... on ChatMessageContent {{ __typename text format items {{ type attachment {{ id uri fileName size width height durationMs summary }} }} }} ... on ChatShareContent {{ __typename shareId urlToken peerInfo {{ id ip port }} name itemCount totalSize expiresAt }} }} status}} }}"#,
            content_input(&content)
        ),
    )
    .await;
    let id = first["sendChatItems"][0]["id"].as_str().unwrap();
    execute(
        &server,
        format!(
            r#"mutation {{ forwardChatItem(id:{}, targets:["peer:local"]) {{id}} }}"#,
            json!(id)
        ),
    )
    .await;
    let forwarded = execute(
        &server,
        format!(r#"mutation {{ forwardChatItem(id:{}, targets:["peer:local","peer:local"]) {{id content {{ ... on ChatMessageContent {{ __typename text format items {{ type attachment {{ id uri fileName size width height durationMs summary }} }} }} ... on ChatShareContent {{ __typename shareId urlToken peerInfo {{ id ip port }} name itemCount totalSize expiresAt }} }}}} }}"#, json!(id)),
    ).await;
    for row in forwarded["forwardChatItem"].as_array().unwrap() {
        assert_eq!(row["content"], first["sendChatItems"][0]["content"]);
    }
    store.release(file.id.clone()).await.unwrap();
    assert_eq!(
        state.db.app_file_get(&file.id).unwrap().unwrap().ref_count,
        4
    );
    let saved: Value =
        first["sendChatItems"][0]["content"].clone();
    assert_eq!(saved["items"][0]["attachment"]["width"], 12);
    assert_eq!(saved["items"][0]["attachment"]["durationMs"], 56);
    execute(
        &server,
        r#"mutation { deleteChatItems(query:"peer:=local") {affectedCount} }"#.into(),
    )
    .await;
    assert!(state.db.app_file_get(&file.id).unwrap().is_none());
    server.shutdown().await;
}
#[tokio::test]
async fn long_text_becomes_one_file_and_invalid_targets_are_rejected() {
    let dir = plain_libs::temporary::tempdir().unwrap();
    let server = server(dir.path());
    let prefix = "文".repeat(249);
    let text = format!("{prefix}{}", "😀".repeat(900));
    let send = |text: &str| format!(
        r#"mutation {{ sendChatItems(id:"01933aa4-5400-7a00-8000-000000000008",targets:["peer:local"],content:{{message:{{text:{}}}}}) {{content {{ ... on ChatMessageContent {{ text items {{ type attachment {{ id uri fileName size summary }} }} }} }} }} }}"#,
        json!(text)
    );
    let result = execute(&server, send(&text)).await;
    let content = &result["sendChatItems"][0]["content"];
    assert_eq!(content["items"].as_array().unwrap().len(), 1);
    assert!(content["text"].is_null());
    assert_eq!(content["items"][0]["type"], "FILE");
    let file = &content["items"][0]["attachment"];
    assert_eq!(file["summary"], prefix);
    assert_eq!(file["size"], text.len());
    let name = file["fileName"].as_str().unwrap();
    assert!(name.starts_with("message-") && name.ends_with(".txt"));
    assert_eq!(execute(&server, send(&text)).await, result);
    let state = server.runtime_state();
    let conflict = server.graphql_executor()
        .execute(Request::new(send(&format!("{text}!"))))
        .await;
    assert_eq!(conflict.errors[0].message, "Chat message ID is already in use");
    assert_eq!(state.db.app_file_count("").unwrap(), 1);
    let suffix = file["uri"].as_str().unwrap().strip_prefix("fid:").unwrap();
    let hash = suffix.split('.').next().unwrap();
    let stored = state.db.app_file_get(hash).unwrap().unwrap();
    assert_eq!(stored.ref_count, 1);
    assert_eq!(std::fs::read(state.directory.join(stored.real_path)).unwrap(), text.as_bytes());
    let rejected = server
        .graphql_executor()
        .execute(Request::new(
            r#"mutation { sendChatItems(id:"01933aa4-5400-7a00-8000-000000000009",targets:["channel:"], content:{message:{text:"bad"}}) {id} }"#,
        ))
        .await;
    assert!(!rejected.errors.is_empty());
    assert_eq!(server.runtime_state().db.get_all_chats().len(), 1);
    execute(&server, r#"mutation { deleteChatItems(query:"peer:=local") {affectedCount} }"#.into()).await;
    assert!(state.db.app_file_get(hash).unwrap().is_none());
    server.shutdown().await;
}

#[tokio::test]
async fn retry_returns_pending_before_platform_transport_completes() {
    let dir = plain_libs::temporary::tempdir().unwrap();
    let server = server(dir.path());
    let (kp, pk) = plain_libs::crypto::ed25519_generate();
    let state = server.runtime_state();
    state
        .prefs
        .set(
            "signature_private_key",
            plain_libs::utils::base64::base64_encode(&kp[..32]),
        )
        .unwrap();
    let mut remote = plain_rs::infrastructure::db::DPeer::new(
        "remote",
        "remote",
        "",
        Some(443),
        plain_rs::features::chat::enums::DeviceType::Phone,
    );
    remote.status = plain_rs::features::chat::enums::PeerStatus::Paired;
    remote.key = plain_libs::utils::base64::base64_encode(&[7; 32]);
    remote.public_key = plain_libs::utils::base64::base64_encode(&pk);
    plain_rs::infrastructure::db::chat_store::peers::save(
        &state.db,
        &[remote],
        plain_rs::infrastructure::db::chat_store::SaveMode::Insert,
    )
    .unwrap();
    let row = plain_rs::features::chat::messages::message_lifecycle::create(
        &state.db,
        "remote",
        "",
        r#"{"type":"MESSAGE","value":{"format":"PLAIN","items":[],"text":"retry"}}"#,
    )
    .unwrap();
    let (generation, mut requests) = crate::test_support::HostRequests::connect(&state.host);
    let result = execute(
        &server,
        format!(
            r#"mutation {{retryChatItem(id:{}) {{status}}}}"#,
            json!(row.id)
        ),
    )
    .await;
    assert_eq!(result["retryChatItem"]["status"], "PENDING");
    let caps = requests.recv().await.unwrap();
    state
        .host
        .reply(generation, json!({"id":caps["id"],"result":["BLE"]}))
        .unwrap();
    let exchange = requests.recv().await.unwrap();
    let result = plain_rs::features::services::peers::ble_transport::test_reply(
        &state.ble_transport,
        &exchange["params"],
        json!({"data":{"createChatItem":{"id":"01933aa4-5400-7a00-8000-000000000013"}}}),
        &[7; 32],
    );
    state
        .host
        .reply(generation, json!({"id":exchange["id"],"result":result}))
        .unwrap();
    tokio::time::timeout(std::time::Duration::from_secs(2), async {
        loop {
            if plain_rs::infrastructure::db::chat_store::messages::get(&state.db, &row.id)
                .unwrap()
                .unwrap()
                .status
                == plain_rs::features::chat::enums::ChatStatus::Sent
            {
                break;
            }
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap();
    state.host.disconnect(generation);
    server.shutdown().await;
}

#[tokio::test]
async fn batch_forward_uses_current_content_and_owns_each_creation_event() {
    let dir = plain_libs::temporary::tempdir().unwrap();
    let server = server(dir.path());
    let state = server.runtime_state();
    let source = execute(
        &server,
        r#"mutation { sendChatItems(id:"01933aa4-5400-7a00-8000-000000000010",targets:["peer:local"], content:{message:{text:"old"}}) {id} }"#.into(),
    )
    .await;
    let id = source["sendChatItems"][0]["id"].as_str().unwrap();
    execute(
        &server,
        format!(
            r#"mutation {{ updateChatItem(id:{}, content:{{message:{{text:"current"}}}}) {{id}} }}"#,
            json!(id)
        ),
    )
    .await;
    let mut events = state.events.subscribe();
    let (_generation, mut host_requests) = crate::test_support::HostRequests::connect(&state.host);
    let result = execute(&server, format!(r#"mutation {{ forwardChatItem(id:{}, targets:["peer:local","peer:local"]) {{id content {{ ... on ChatMessageContent {{ __typename text format items {{ type attachment {{ id uri fileName size width height durationMs summary }} }} }} ... on ChatShareContent {{ __typename shareId urlToken peerInfo {{ id ip port }} name itemCount totalSize expiresAt }} }} status}} }}"#, json!(id))).await;
    let rows = result["forwardChatItem"].as_array().unwrap();
    assert_eq!(rows.len(), 2);
    assert_ne!(rows[0]["id"], rows[1]["id"]);
    for row in rows {
        assert_eq!(row["status"], "SENT");
        assert_eq!(
            row["content"]["text"],
            "current"
        );
    }
    let mut created = 0;
    while let Ok(event) = events.try_recv() {
        assert_ne!(event.event_type, "CONTENT_CHANGED");
        created +=
            usize::from(event.event_type == plain_rs::features::chat::events::WS_MESSAGE_CREATED);
    }
    assert_eq!(created, 2);
    assert!(host_requests.try_recv().is_err());
    for (source, targets) in [
        (id, vec!["local", "channel:"]),
        ("missing", vec!["local"]),
        (id, vec!["local"; 129]),
    ] {
        let result = server
            .graphql_executor()
            .execute(Request::new(format!(
                "mutation {{ forwardChatItem(id:{}, targets:{}) {{id}} }}",
                json!(source),
                json!(targets)
            )))
            .await;
        assert!(!result.errors.is_empty());
    }
    let empty = execute(
        &server,
        r#"mutation { forwardChatItem(id:"missing", targets:[]) {id} }"#.into(),
    )
    .await;
    assert_eq!(empty["forwardChatItem"], json!([]));
    assert_eq!(state.db.get_all_chats().len(), 3);
    assert!(events.try_recv().is_err());
    server.shutdown().await;
}

#[path = "targets.rs"]
mod target_tests;

fn content_input(content: &str) -> String {
    let value: Value = plain_libs::serde_json::from_str(content).unwrap();
    let field = match value["type"].as_str().unwrap() {
        "MESSAGE" => "message", "SHARE" => "share", _ => panic!("Unknown fixture content"),
    };
    fn literal(value: &Value) -> String {
        match value {
            Value::Object(fields) => format!("{{{}}}", fields.iter().map(|(key, value)| format!("{key}:{}", if matches!(key.as_str(), "format" | "type") { value.as_str().unwrap().to_owned() } else { literal(value) })).collect::<Vec<_>>().join(",")),
            Value::Array(values) => format!("[{}]", values.iter().map(literal).collect::<Vec<_>>().join(",")),
            value => value.to_string(),
        }
    }
    format!("{{{field}:{}}}", literal(&value["value"]))
}
