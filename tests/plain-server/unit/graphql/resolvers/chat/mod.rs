use plain_rs::infrastructure::db::DChat;
use crate::test_support::schema::SchemaFixture as PublicSchema;
use plain_libs::protocols::http_client;
use plain_rs::features::prefs::Prefs;
use plain_rs::infrastructure::db::Db;
use plain_rs::infrastructure::host::bridge::Host;
use plain_libs::serde_json::{Value, json};
use std::sync::Arc;

fn stub(host: Arc<Host>, handler: impl Fn(&str, Value) -> Value + Send + 'static) {
    let (generation, mut requests) = host.connect();
    let host = host.clone();
    tokio::spawn(async move {
        while let Some(request) = requests.recv().await {
            let Some(id) = request["id"].as_u64() else {
                continue;
            };
            let result = handler(
                &request["method"].as_str().unwrap_or_default(),
                request["params"].clone(),
            );
            let _ = host.reply(generation, json!({ "id": id, "result": result }));
        }
    });
}

fn fixture_with(
    handler: impl Fn(&str, Value) -> Value + Send + 'static,
) -> (plain_libs::temporary::TempDir, PublicSchema) {
    let dir = plain_libs::temporary::tempdir().unwrap();
    let prefs = Arc::new(Prefs::load(&dir.path().join("prefs.json")).unwrap());
    let db = Arc::new(Db::open(&dir.path().join("data.db")).unwrap());
    let host = Arc::new(Host::default());
    stub(host.clone(), handler);
    let directory = dir.path().to_path_buf();
    let (events, _) = tokio::sync::broadcast::channel(16);
    (
        dir,
        crate::test_support::schema::build(host, events, prefs, db, directory),
    )
}

/// The message reads must not touch the platform: they are the same store
/// queries the app's own chat list runs.
fn fixture() -> (plain_libs::temporary::TempDir, PublicSchema) {
    fixture_with(|method, _| panic!("unexpected host call {method}"))
}

fn database(schema: &PublicSchema) -> &Arc<Db> {
    schema.data::<Arc<Db>>().unwrap()
}

async fn query(schema: &PublicSchema, document: &str) -> Value {
    plain_libs::serde_json::to_value(schema.execute(document).await).unwrap()
}

fn seed(db: &Arc<Db>, id: &str, from: &str, to: &str, channel: &str, content: &str, at: &str) {
    db.insert_chat(&DChat {
        id: id.to_string(),
        from_id: from.to_string(),
        to_id: to.to_string(),
        channel_id: (!channel.is_empty()).then(|| channel.to_string()),
        content: json!({"type":"MESSAGE","value":{"format":"PLAIN","items":[],"text":content}}).to_string(),
        status: plain_rs::features::chat::enums::ChatStatus::Sent,
        status_data: None,
        created_at: at.to_string(),
        updated_at: at.to_string(),
    })
    .unwrap();
}

const T1: &str = "2026-01-02T03:04:05+00:00";
const T2: &str = "2026-01-02T04:04:05+00:00";

/// `channelId` is "" in the store for a direct message. The contract says
/// null, and a client that filters on it must not have to treat "" as a
/// channel that happens to be empty.
#[tokio::test]
async fn a_direct_message_has_no_channel_id() {
    let (_dir, schema) = fixture();
    seed(database(&schema), "m1", "me", "peer-1", "", "hello", T1);

    let items = query(
        &schema,
        r#"query { chatItems(query:"peer:peer-1", offset: 0, limit: 10, sortBy: OLDEST_FIRST) {
            id fromId toId channelId content { ... on ChatMessageContent { __typename text format items { type attachment { id uri fileName size width height durationMs summary } } } ... on ChatShareContent { __typename shareId urlToken peerInfo { id ip port } name itemCount totalSize expiresAt } } status deliveryResults {peerId peerName error} createdAt updatedAt
        } }"#,
    )
    .await;
    let rows = items["data"]["chatItems"].as_array().unwrap();
    assert_eq!(rows.len(), 1, "{items}");
    let row = &rows[0];
    assert!(row["channelId"].is_null(), "{items}");
    assert_eq!(row["fromId"], "me");
    assert_eq!(row["toId"], "peer-1");
    assert_eq!(row["content"]["text"], "hello");
    assert_eq!(row["status"], "SENT");
}

/// A `peer:` prefix names the same conversation as the bare id, because the
/// app's own send path writes both.
#[tokio::test]
async fn a_peer_prefixed_target_names_the_same_conversation() {
    let (_dir, schema) = fixture();
    seed(database(&schema), "m1", "me", "peer-1", "", "hello", T1);

    let prefixed = query(
        &schema,
        r#"query { chatItems(query:"peer:peer-1", offset: 0, limit: 10, sortBy: OLDEST_FIRST) { id } }"#,
    )
    .await;
    assert_eq!(
        prefixed["data"]["chatItems"].as_array().map(Vec::len),
        Some(1),
        "{prefixed}"
    );
}

#[tokio::test]
async fn a_channel_message_carries_its_channel_and_stays_out_of_the_peer_list() {
    let (_dir, schema) = fixture();
    let db = database(&schema);
    seed(db, "c1", "me", "", "chan-1", "for the channel", T1);
    seed(db, "m1", "me", "peer-1", "", "direct", T2);

    let channel = query(
        &schema,
        r#"query { chatItems(query:"channel:chan-1", offset: 0, limit: 10, sortBy: OLDEST_FIRST) {
            id channelId toId
        } }"#,
    )
    .await;
    let rows = channel["data"]["chatItems"].as_array().unwrap();
    assert_eq!(rows.len(), 1, "{channel}");
    assert_eq!(rows[0]["channelId"], "chan-1");

    let peer = query(
        &schema,
        r#"query { chatItems(query:"peer:peer-1", offset: 0, limit: 10, sortBy: OLDEST_FIRST) { id } }"#,
    )
    .await;
    assert_eq!(
        peer["data"]["chatItems"].as_array().map(Vec::len),
        Some(1),
        "{peer}"
    );
}

/// The page is newest-first internally but handed back oldest-first, which
/// is what lets a client render the page in order without reversing it.
#[tokio::test]
async fn a_page_comes_back_oldest_first() {
    let (_dir, schema) = fixture();
    let db = database(&schema);
    seed(db, "m1", "me", "peer-1", "", "first", T1);
    seed(db, "m2", "me", "peer-1", "", "second", T2);

    let items = query(
        &schema,
        r#"query { chatItems(query:"peer:peer-1", offset: 0, limit: 10, sortBy: OLDEST_FIRST) { id content { ... on ChatMessageContent { __typename text format items { type attachment { id uri fileName size width height durationMs summary } } } ... on ChatShareContent { __typename shareId urlToken peerInfo { id ip port } name itemCount totalSize expiresAt } } } }"#,
    )
    .await;
    let rows = items["data"]["chatItems"].as_array().unwrap();
    let ids: Vec<&str> = rows.iter().map(|row| row["id"].as_str().unwrap()).collect();
    assert_eq!(ids, vec!["m1", "m2"], "{items}");
}

#[tokio::test]
async fn the_text_field_filters_before_the_page_is_cut() {
    let (_dir, schema) = fixture();
    let db = database(&schema);
    seed(db, "m1", "me", "peer-1", "", "buy milk", T1);
    seed(db, "m2", "me", "peer-1", "", "call mum", T2);
    seed(db, "m3", "me", "peer-1", "", "buy bread", T2);

    let items = query(
        &schema,
        r#"query { chatItems(query:"peer:peer-1 text:buy", offset: 0, limit: 10, sortBy: OLDEST_FIRST) { content { ... on ChatMessageContent { __typename text format items { type attachment { id uri fileName size width height durationMs summary } } } ... on ChatShareContent { __typename shareId urlToken peerInfo { id ip port } name itemCount totalSize expiresAt } } } }"#,
    )
    .await;
    let rows = items["data"]["chatItems"].as_array().unwrap();
    assert_eq!(rows.len(), 2, "{items}");
}

#[cfg(feature = "http_transport")]
#[tokio::test]
async fn the_latest_page_covers_every_conversation() {
    let (_dir, server) = channel_fixture();
    let state = server.runtime_state();
    let db = &state.db;
    seed(db, "m1", "me", "peer-1", "", "first", T1);
    seed(db, "m2", "me", "peer-1", "", "second", T2);
    seed(db, "c1", "me", "", "chan-1", "channel note", T2);

    db.upsert_peer(&plain_rs::infrastructure::db::DPeer::new(
        "peer-1",
        "fixture",
        "",
        None,
        plain_rs::features::chat::enums::DeviceType::Unknown,
    ));
    let mut channel = plain_rs::infrastructure::db::DChannel::new("fixture", "me");
    channel.id = "chan-1".into();
    db.insert_channel(&channel).unwrap();
    let latest = channel_query(
        &state,
        r#"query { chatConversations { id chat { id content { ... on ChatMessageContent { __typename text format items { type attachment { id uri fileName size width height durationMs summary } } } ... on ChatShareContent { __typename shareId urlToken peerInfo { id ip port } name itemCount totalSize expiresAt } } } } }"#,
    )
    .await;
    assert!(latest.get("errors").is_none(), "{latest}");
    let rows = latest["data"]["chatConversations"].as_array().unwrap();
    assert_eq!(rows.len(), 2, "{latest}");
    let ids: std::collections::HashSet<&str> = rows
        .iter()
        .map(|row| row["chat"]["id"].as_str().unwrap())
        .collect();
    assert!(ids.contains("m2"), "{latest}");
    assert!(ids.contains("c1"), "{latest}");
    assert!(!ids.contains("m1"), "{latest}");
    server.shutdown().await;
}

// ── the mutations, which are commands rather than store writes ──────────

#[cfg(feature = "http_transport")]
fn chat_fixture() -> (plain_libs::temporary::TempDir, crate::server::ContentServer) {
    let (dir, server) = channel_fixture();
    let (key, _) = plain_libs::crypto::ed25519_generate();
    server
        .runtime_state()
        .prefs
        .set(
            "signature_private_key",
            plain_libs::utils::base64::base64_encode(&key[..32]),
        )
        .unwrap();
    (dir, server)
}

#[cfg(feature = "http_transport")]
#[tokio::test]
async fn sending_persists_and_emits_without_native_business_callbacks() {
    let (_dir, server) = chat_fixture();
    let state = server.runtime_state();
    let mut events = state.events.subscribe();
    let sent = channel_query(&state, r#"mutation { sendChatItems(id:"01933aa4-5400-7a00-8000-000000000015",targets:["peer:local"], content:{message:{text:"hello"}}) { id fromId toId channelId status } }"#).await;
    let rows = sent["data"]["sendChatItems"].as_array().unwrap();
    assert_eq!(rows.len(), 1, "{sent}");
    assert!(rows[0]["channelId"].is_null(), "{sent}");
    assert!(
        plain_rs::infrastructure::db::chat_store::messages::get(
            &state.db,
            rows[0]["id"].as_str().unwrap()
        )
        .unwrap()
        .is_some()
    );
    assert_eq!(
        events.recv().await.unwrap().event_type,
        plain_rs::features::chat::events::WS_MESSAGE_CREATED
    );
    server.shutdown().await;
}

#[cfg(feature = "http_transport")]
#[tokio::test]
async fn bulk_delete_preserves_literal_id_boundaries_instead_of_retargeting_trimmed_ids() {
    let (_directory, server) = chat_fixture();
    let state = server.runtime_state();
    for id in ["literal-id", " literal-id "] {
        seed(
            &state.db,
            id,
            "me",
            "peer",
            "",
            r#"{"type":"MESSAGE","value":{"format":"PLAIN","items":[],"text":"owned fixture"}}"#,
            T1,
        );
    }
    let deleted = channel_query(
        &state,
        &format!(
            "mutation {{ deleteChatItems(query: {}) {{ affectedCount }} }}",
            plain_libs::serde_json::to_string(r"ids:=\ literal-id\ ").unwrap(),
        ),
    )
    .await;
    assert!(deleted["errors"].is_null(), "{deleted}");
    assert_eq!(deleted["data"]["deleteChatItems"]["affectedCount"], 1);
    assert!(
        plain_rs::infrastructure::db::chat_store::messages::get(&state.db, "literal-id")
            .unwrap()
            .is_some()
    );
    assert!(
        plain_rs::infrastructure::db::chat_store::messages::get(&state.db, " literal-id ")
            .unwrap()
            .is_none()
    );
    server.shutdown().await;
}

#[cfg(feature = "http_transport")]
#[tokio::test]
async fn bulk_delete_counts_persisted_rows() {
    let (_dir, server) = chat_fixture();
    let state = server.runtime_state();
    for id in ["m1", "m2", "m3"] {
        seed(
            &state.db,
            id,
            "me",
            "",
            "chan-1",
            r#"{"type":"MESSAGE","value":{"format":"PLAIN","items":[],"text":"hello"}}"#,
            T1,
        );
    }
    seed(
        &state.db,
        "other-channel-message",
        "me",
        "",
        "chan-2",
        r#"{"type":"MESSAGE","value":{"format":"PLAIN","items":[],"text":"keep"}}"#,
        T1,
    );
    let deleted = channel_query(
        &state,
        r#"mutation { deleteChatItems(query: "channel:chan-1") { affectedCount } }"#,
    )
    .await;
    assert_eq!(
        deleted["data"]["deleteChatItems"]["affectedCount"], 3,
        "{deleted}"
    );
    assert!(
        plain_rs::infrastructure::db::chat_store::messages::get(&state.db, "m1")
            .unwrap()
            .is_none()
    );
    assert!(
        plain_rs::infrastructure::db::chat_store::messages::get(&state.db, "other-channel-message")
            .unwrap()
            .is_some()
    );
    server.shutdown().await;
}

#[cfg(feature = "http_transport")]
#[tokio::test]
async fn deleting_one_item_is_idempotent() {
    let (_dir, server) = chat_fixture();
    let state = server.runtime_state();
    seed(
        &state.db,
        "m1",
        "me",
        "local",
        "",
        r#"{"type":"MESSAGE","value":{"format":"PLAIN","items":[],"text":"hello"}}"#,
        T1,
    );
    for count in [1, 0] {
        let deleted = channel_query(&state, r#"mutation { deleteChatItems(query: "ids:m1") { affectedCount } }"#).await;
        assert_eq!(deleted["data"]["deleteChatItems"]["affectedCount"], count, "{deleted}");
    }
    server.shutdown().await;
}

#[cfg(feature = "http_transport")]
#[tokio::test]
async fn retrying_reports_the_persisted_row() {
    let (_dir, server) = chat_fixture();
    let state = server.runtime_state();
    seed(
        &state.db,
        "new-1",
        "me",
        "local",
        "",
        r#"{"type":"MESSAGE","value":{"format":"PLAIN","items":[],"text":"hello"}}"#,
        T1,
    );
    let retried = channel_query(
        &state,
        r#"mutation { retryChatItem(id: "new-1") { id status } }"#,
    )
    .await;
    assert_eq!(retried["data"]["retryChatItem"]["id"], "new-1", "{retried}");
    let targeted = channel_query(
        &state,
        r#"mutation { retryChatItem(id: "new-1", recipientIds: ["peer"]) { id } }"#,
    )
    .await;
    assert_eq!(
        targeted["errors"][0]["message"],
        "Targeted retry requires a channel",
        "{targeted}"
    );
    server.shutdown().await;
}

#[cfg(feature = "http_transport")]
#[tokio::test]
async fn retrying_an_unknown_id_is_an_error() {
    let (_dir, server) = chat_fixture();
    let state = server.runtime_state();
    let retried = channel_query(&state, r#"mutation { retryChatItem(id: "nope") { id } }"#).await;
    assert!(
        !retried["errors"].as_array().is_none_or(Vec::is_empty),
        "{retried}"
    );
    server.shutdown().await;
}

// Channel roots execute against the same runtime as the mobile endpoint.
#[cfg(feature = "http_transport")]
fn channel_fixture() -> (plain_libs::temporary::TempDir, crate::server::ContentServer) {
    let dir = plain_libs::temporary::tempdir().unwrap();
    let prefs = Arc::new(Prefs::load(&dir.path().join("prefs.json")).unwrap());
    let server = crate::server::ContentServer::start(
        dir.path(),
        &plain_libs::utils::base64::base64_encode(&[3; 32]),
        prefs,
    )
    .unwrap();
    (dir, server)
}
#[cfg(feature = "http_transport")]
async fn channel_query(state: &crate::server::ServerState, document: &str) -> Value {
    let bytes = crate::http::graphql::run(
        &state.public,
        &json!({"query":document}).to_string(),
        Some(state.clone()),
    )
    .await
    .unwrap();
    plain_libs::serde_json::from_slice(&bytes).unwrap()
}
#[cfg(feature = "http_transport")]
#[tokio::test]
async fn channel_roots_read_current_store_and_share_runtime_mutations_without_host() {
    let (_dir, server) = channel_fixture();
    let state = server.runtime_state();
    let mut events = state.events.subscribe();
    let created = channel_query(&state, r#"mutation { createChatChannel(name:"General") { id name ownerId version members { peerId status } } }"#).await;
    assert!(
        created["errors"].as_array().is_none_or(Vec::is_empty),
        "{created}"
    );
    let id = created["data"]["createChatChannel"]["id"].as_str().unwrap();
    assert_eq!(created["data"]["createChatChannel"]["ownerId"], state.native_client_id().unwrap());
    let event: Value = plain_libs::serde_json::from_str(&events.recv().await.unwrap().payload).unwrap();
    assert_eq!(event["channels"][0]["id"], id);
    assert!(event["channels"][0].get("key").is_none());
    assert_eq!(event["channels"][0].as_object().unwrap().len(), 9);
    assert_eq!(event["channels"][0]["members"][0]["peerId"], state.native_client_id().unwrap());
    let renamed = channel_query(
        &state,
        &format!(
            r#"mutation {{ updateChatChannel(id:"{id}",name:"Renamed") {{ name version }} }}"#
        ),
    )
    .await;
    assert_eq!(
        renamed["data"]["updateChatChannel"]["name"], "Renamed",
        "{renamed}"
    );
    assert_eq!(renamed["data"]["updateChatChannel"]["version"], 2);
    let invite = |peer_id: &str| {
        format!(
            r#"mutation {{ addChatChannelMember(id:"{id}",peerId:"{peer_id}") {{ members {{ peerId status }} version }} }}"#
        )
    };
    let unpaired = channel_query(&state, &invite("unknown")).await;
    assert_eq!(unpaired["errors"][0]["message"], "Peer not found");
    assert_eq!(
        plain_rs::infrastructure::db::chat_store::channels::get(&state.db, id)
            .unwrap()
            .unwrap()
            .version,
        2
    );
    let mut peer = plain_rs::infrastructure::db::DPeer::new(
        "paired",
        "Paired fixture",
        "",
        None,
        plain_rs::features::chat::enums::DeviceType::Phone,
    );
    peer.status = plain_rs::features::chat::enums::PeerStatus::Paired;
    peer.key = plain_libs::utils::base64::base64_encode(&[7; 32]);
    peer.public_key = plain_libs::utils::base64::base64_encode(&[19; 32]);
    peer.encryption_public_key = Some(plain_libs::crypto::hpke::public_key(&[22; 32]));
    plain_rs::infrastructure::db::chat_store::peers::save(
        &state.db,
        &[peer],
        plain_rs::infrastructure::db::chat_store::SaveMode::Insert,
    )
    .unwrap();
    let invited = channel_query(&state, &invite("paired")).await;
    assert_eq!(
        invited["data"]["addChatChannelMember"]["version"], 3,
        "{invited}"
    );
    assert_eq!(
        invited["data"]["addChatChannelMember"]["members"][1]["status"],
        "PENDING"
    );
    let listed = channel_query(
        &state,
        "{ chatChannels { id name version members { peerId status } } }",
    )
    .await;
    assert_eq!(
        listed["data"]["chatChannels"][0]["name"], "Renamed",
        "{listed}"
    );
    assert_eq!(listed["data"]["chatChannels"][0]["version"], 3);
    let kicked = channel_query(&state, &format!(r#"mutation {{ removeChatChannelMember(id:"{id}",peerId:"paired") {{ version members {{ peerId }} }} }}"#)).await;
    assert_eq!(
        kicked["data"]["removeChatChannelMember"]["version"], 4,
        "{kicked}"
    );
    assert_eq!(
        kicked["data"]["removeChatChannelMember"]["members"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    for action in ["leaveChatChannel", "acceptChatChannelInvite"] {
        let rejected =
            channel_query(&state, &format!(r#"mutation {{ {action}(id:"{id}") }}"#)).await;
        assert!(
            !rejected["errors"].as_array().is_none_or(Vec::is_empty),
            "{rejected}"
        );
    }
    let deleted = channel_query(
        &state,
        &format!(r#"mutation {{ deleteChatChannel(id:"{id}") }}"#),
    )
    .await;
    assert_eq!(deleted["data"]["deleteChatChannel"], true, "{deleted}");
    assert!(
        plain_rs::infrastructure::db::chat_store::channels::get(&state.db, id)
            .unwrap()
            .is_none()
    );
    let missing = channel_query(
        &state,
        r#"mutation { declineChatChannelInvite(id:"missing") }"#,
    )
    .await;
    assert!(
        !missing["errors"].as_array().is_none_or(Vec::is_empty),
        "{missing}"
    );
    let mut last = Value::Null;
    while let Ok(event) = events.try_recv() {
        last = plain_libs::serde_json::from_str(&event.payload).unwrap();
    }
    assert_eq!(last["channels"], json!([]));
    server.shutdown().await;
}
#[cfg(feature = "http_transport")]
#[tokio::test]
async fn channel_query_reads_all_statuses_sorted_by_name_without_native_cache() {
    let (_dir, server) = channel_fixture();
    let state = server.runtime_state();
    for (name, status) in [
        (
            "Zed",
            plain_rs::features::chat::enums::ChannelStatus::Joined,
        ),
        (
            "Alpha",
            plain_rs::features::chat::enums::ChannelStatus::Left,
        ),
    ] {
        let mut row =
            plain_rs::features::chat::channels::state::create(&state.db, &state.native_client_id().unwrap(), name).unwrap();
        row.status = status;
        plain_rs::infrastructure::db::chat_store::channels::save(
            &state.db,
            &[row],
            plain_rs::infrastructure::db::chat_store::SaveMode::Update,
        )
        .unwrap();
    }
    let result = channel_query(&state, "{ chatChannels { name status } }").await;
    assert_eq!(
        result["data"]["chatChannels"],
        json!([{"name":"Alpha","status":"LEFT"},{"name":"Zed","status":"JOINED"}]),
        "{result}"
    );
    server.shutdown().await;
}

#[cfg(feature = "http_transport")]
#[tokio::test]
async fn channel_snapshot_recovers_current_public_list_without_emitting_another_event() {
    let (_dir, server) = channel_fixture();
    let state = server.runtime_state();
    let channel =
        plain_rs::features::chat::channels::state::create(&state.db, &state.native_client_id().unwrap(), "before-reconnect")
            .unwrap();
    let mut events = state.events.subscribe();
    let client = http_client::builder().build().unwrap();
    let response = client
        .post(format!("http://127.0.0.1:{}/graphql", server.port))
        .bearer_auth(plain_libs::utils::base64::base64_encode(&[3; 32]))
        .header("Content-Type", "application/json")
        .body(json!({"query":"{ chatChannels { id name } }"}).to_string())
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 200);
    let snapshot: Value = plain_libs::serde_json::from_str(&response.text().await.unwrap()).unwrap();
    assert_eq!(snapshot["data"]["chatChannels"][0]["id"], channel.id);
    assert!(snapshot["data"]["chatChannels"][0].get("key").is_none());
    assert!(events.try_recv().is_err());
    server.shutdown().await;
}

#[tokio::test]
async fn channel_action_projection_matches_rust_event_projection_without_host_calls() {
    let (_directory, schema) = fixture();
    let actor = schema
        .data::<plain_rs::runtime::Runtime>()
        .unwrap()
        .native_client_id()
        .unwrap();
    let channel = plain_rs::features::chat::channels::state::create(
        database(&schema),
        "fixture-owner",
        "Fixture channel",
    )
    .unwrap();
    let event = plain_rs::features::chat::events::channel_to_json(&channel, &actor);
    let result = query(
        &schema,
        "{ chatChannels { id actions { isOwner canRename canManageMembers canLeave canDelete } } }",
    )
    .await;
    assert!(result.get("errors").is_none(), "{result}");
    let row = &result["data"]["chatChannels"][0];
    assert_eq!(row["id"], channel.id);
    assert_eq!(row["actions"], event["actions"]);
    assert_eq!(
        row["actions"],
        json!({"isOwner":false,"canRename":false,"canManageMembers":false,"canLeave":true,"canDelete":false})
    );
}

#[cfg(feature = "http_transport")]
#[tokio::test]
async fn channel_list_is_local_and_sync_applies_the_signed_snapshot_before_returning() {
    use plain_rs::features::chat::channels::messages::ChannelMember;
    use plain_rs::infrastructure::db::chat_store::{SaveMode, channels, peers};

    let (_member_dir, member) = channel_fixture();
    let (_owner_dir, owner) = channel_fixture();
    let member_state = member.runtime_state();
    let owner_state = owner.runtime_state();
    let member_id = member_state.native_client_id().unwrap();
    let owner_id = owner_state.native_client_id().unwrap();
    let (cert, key) = plain_libs::tls::generate_pem(&["localhost".into()]).unwrap();
    let (_, port) = owner.start_public(0, 0, cert, key).await.unwrap();

    peers::save(&member_state.db, &[channel_peer(&owner_state, Some(port))], SaveMode::Insert).unwrap();
    peers::save(&owner_state.db, &[channel_peer(&member_state, None)], SaveMode::Insert).unwrap();
    let mut stale = plain_rs::features::chat::channels::state::create(&owner_state.db, &owner_id, "Before").unwrap();
    stale.members = plain_libs::serde_json::to_string(&[ChannelMember::new(&owner_id), ChannelMember::new(&member_id)]).unwrap();
    channels::save(&member_state.db, std::slice::from_ref(&stale), SaveMode::Insert).unwrap();
    let mut fresh = stale.clone();
    fresh.version += 1;
    fresh.name = "After".into();
    channels::save(&owner_state.db, &[fresh], SaveMode::Update).unwrap();

    let mut events = member_state.events.subscribe();
    let normal = channel_query(&member_state, "{chatChannels { name version }}").await;
    assert_eq!(normal["data"]["chatChannels"][0]["name"], "Before");
    assert!(events.try_recv().is_err());
    let synced = channel_query(&member_state, "mutation { syncChatChannels }").await;
    assert_eq!(synced["data"]["syncChatChannels"], true, "{synced}");
    let updated = events.try_recv().expect("sync emits the change before returning");
    assert_eq!(updated.event_type, plain_rs::features::chat::events::WS_CHANNELS_UPDATED);
    let update: Value = plain_libs::serde_json::from_str(&updated.payload).unwrap();
    assert_eq!(update["channels"][0]["name"], "After");
    assert_eq!(channels::get(&member_state.db, &stale.id).unwrap().unwrap().version, stale.version + 1);
    let synced = channel_query(&member_state, "mutation { syncChatChannels }").await;
    assert_eq!(synced["data"]["syncChatChannels"], true, "{synced}");
    assert!(events.try_recv().is_err());
    let mut incomplete = channels::get(&owner_state.db, &stale.id).unwrap().unwrap();
    incomplete.members = plain_libs::serde_json::to_string(&[
        ChannelMember::new(&owner_id), ChannelMember::new(&member_id), ChannelMember::new("missing-peer"),
    ]).unwrap();
    channels::save(&owner_state.db, &[incomplete], SaveMode::Update).unwrap();
    let synced = channel_query(&member_state, "mutation { syncChatChannels }").await;
    assert_eq!(synced["data"]["syncChatChannels"], true, "{synced}");
    assert_eq!(channels::get(&member_state.db, &stale.id).unwrap().unwrap().status, stale.status);
    assert!(events.try_recv().is_err());
    owner_state.db.with_conn(|conn| conn.execute("DELETE FROM chat_channels WHERE id=?1", [&stale.id])).unwrap();
    let synced = channel_query(&member_state, "mutation { syncChatChannels }").await;
    assert_eq!(synced["data"]["syncChatChannels"], true, "{synced}");
    let removed = channels::get(&member_state.db, &stale.id).unwrap().unwrap();
    assert_eq!(removed.status, plain_rs::features::chat::enums::ChannelStatus::Kicked);
    assert_eq!(removed.version, stale.version + 1);
    assert!(events.try_recv().is_ok());
    member.shutdown().await;
    owner.shutdown().await;
}

#[cfg(feature = "http_transport")]
fn channel_peer(state: &crate::server::ServerState, port: Option<u16>) -> plain_rs::infrastructure::db::DPeer {
    use plain_libs::utils::base64::base64_encode;
    use plain_rs::features::chat::enums::{DeviceType, PeerStatus};
    use plain_rs::features::prefs::security;
    let mut peer = plain_rs::infrastructure::db::DPeer::new(
        &state.native_client_id().unwrap(), "Fixture", "127.0.0.1", port, DeviceType::Computer,
    );
    peer.status = PeerStatus::Channel;
    peer.encryption_public_key = Some(security::encryption_public_key(&state.prefs).unwrap());
    peer.public_key = base64_encode(&security::signing_keypair(&state.prefs).unwrap()[32..]);
    peer
}

#[cfg(feature = "http_transport")]
#[tokio::test]
async fn channel_attachment_links_keep_the_bytes_of_each_actual_send() {
    use plain_rs::features::chat::channels::messages::ChannelMember;
    use plain_rs::features::chat::enums::ChatStatus;
    use plain_rs::features::services::chat::chat_actions;
    use plain_rs::infrastructure::db::chat_store::{SaveMode, channels, peers};

    let (_sender_dir, sender) = channel_fixture();
    let (_receiver_dir, receiver) = channel_fixture();
    let sender_state = sender.runtime_state();
    let receiver_state = receiver.runtime_state();
    let (cert, key) = plain_libs::tls::generate_pem(&["localhost".into()]).unwrap();
    let (_, sender_port) = sender.start_public(0, 0, cert.clone(), key.clone()).await.unwrap();
    let (_, receiver_port) = receiver.start_public(0, 0, cert, key).await.unwrap();
    peers::save(&sender_state.db, &[channel_peer(&receiver_state, Some(receiver_port))], SaveMode::Insert).unwrap();
    peers::save(&receiver_state.db, &[channel_peer(&sender_state, Some(sender_port))], SaveMode::Insert).unwrap();
    let sender_id = sender_state.native_client_id().unwrap();
    let receiver_id = receiver_state.native_client_id().unwrap();
    let mut channel = plain_rs::features::chat::channels::state::create(&sender_state.db, &sender_id, "Attachments").unwrap();
    channel.members = plain_libs::serde_json::to_string(&[ChannelMember::new(&sender_id), ChannelMember::new(&receiver_id)]).unwrap();
    channels::save(&sender_state.db, std::slice::from_ref(&channel), SaveMode::Update).unwrap();
    channels::save(&receiver_state.db, std::slice::from_ref(&channel), SaveMode::Insert).unwrap();
    let source = plain_libs::temporary::tempdir().unwrap();
    let path = source.path().join("fixture.txt");
    let client = plain_libs::protocols::http_client::builder()
        .no_proxy().danger_accept_invalid_certs(true).build().unwrap();
    let mut links = Vec::new();
    let mut receiver_events = receiver_state.events.subscribe();
    let message_id = || plain_rs::features::record_id::parse(&plain_rs::features::record_id::generate()).unwrap();
    for (text, bytes) in [("first", b"first"), ("later", b"later"), ("entry", b"entry")] {
        let uri = if text == "entry" {
            use std::io::Write;
            let archive = source.path().join("fixture.zip");
            let mut zip = plain_libs::zip::ZipWriter::new(std::fs::File::create(&archive).unwrap());
            zip.start_file("file.txt", plain_libs::zip::write::SimpleFileOptions::default()).unwrap();
            zip.write_all(bytes).unwrap();
            zip.finish().unwrap();
            format!("{}!zip!/file.txt", archive.display())
        } else {
            std::fs::write(&path, bytes).unwrap();
            path.display().to_string()
        };
        let attachment = json!({"type":"FILE","attachment":{"id":"file","uri":uri,"size":bytes.len(),
            "durationMs":0,"width":0,"height":0,"summary":"","fileName":"fixture.txt"}});
        if text == "entry" {
            let duplicate = json!({"type":"MESSAGE","value":{"format":"PLAIN",
                "items":[attachment.clone(), attachment.clone()]}}).to_string();
            let err = chat_actions::send_with_id(&sender_state, message_id(), (String::new(), channel.id.clone()), &duplicate)
                .await.unwrap_err();
            assert_eq!(err.to_string(), "Chat attachment IDs must be unique");
        }
        let content = json!({"type":"MESSAGE","value":{"format":"PLAIN","text":text,"items":[attachment]}}).to_string();
        let sent = chat_actions::send_with_id(&sender_state, message_id(), (String::new(), channel.id.clone()), &content)
            .await.unwrap();
        assert_eq!(sent.status, ChatStatus::Sent, "{:?}", sent.status_data);
        tokio::time::timeout(std::time::Duration::from_secs(8), async {
            loop {
                let event = receiver_events.recv().await.unwrap();
                if event.event_type != plain_rs::features::chat::events::WS_MESSAGE_CREATED
                    && event.event_type != plain_rs::features::chat::events::WS_MESSAGE_UPDATED { continue; }
                let rows: Value = plain_libs::serde_json::from_str(&event.payload).unwrap();
                let content: Value = plain_libs::serde_json::from_str(rows[0]["content"].as_str().unwrap()).unwrap();
                if content["value"]["text"] != text { continue; }
                let uri = content["value"]["items"][0]["attachment"]["uri"].as_str().unwrap();
                if let Some(link) = uri.strip_prefix("fsid:") {
                    links.push(link.to_owned());
                } else if let Some(suffix) = uri.strip_prefix("fid:") {
                    let store = plain_rs::features::files::app_files::FileStore::new(
                        receiver_state.db.clone(), receiver_state.directory.clone(),
                    );
                    assert_eq!(std::fs::read(store.resolve(suffix).unwrap()).unwrap(), bytes);
                    break;
                }
            }
        }).await.unwrap();
        if text == "first" {
            std::fs::remove_file(&path).unwrap();
            let retry = plain_rs::features::services::chat::chat_delivery::deliver_observed(
                &sender_state, &sent.id, Some(vec![receiver_id.clone()]),
                plain_rs::infrastructure::transport::router::Attempt::Retry, |_| {},
            ).await.unwrap();
            assert_eq!(retry.chat.unwrap().status, ChatStatus::Sent);
            assert_eq!(receiver_state.db.get_all_chats().len(), 1);
        }
    }
    assert_eq!(links.len(), 3);
    for (link, bytes) in links.iter().zip([b"first", b"later", b"entry"]) {
        let url = plain_rs::features::services::files::links::download_url(link);
        let response = client.get(format!("https://127.0.0.1:{sender_port}{url}")).send().await.unwrap();
        assert!(response.status().is_success());
        assert_eq!(response.bytes().await.unwrap().as_ref(), bytes);
    }
    sender.shutdown().await;
    receiver.shutdown().await;
}

#[cfg(feature = "http_transport")]
#[tokio::test]
async fn remote_channel_attachment_import_requires_storage_before_creating_a_message() {
    let (_dir, server) = channel_fixture();
    let state = server.runtime_state();
    state.prefs.set("api_permissions", Vec::<String>::new()).unwrap();
    let result = channel_query(&state, r#"mutation {
        sendChatItems(id:"01933aa4-5400-7a00-8000-000000000016",targets:["channel:fixture"],content:{message:{format:PLAIN,items:[
            {type:FILE,attachment:{id:"file",uri:"/fixture.txt",size:1}}
        ]}}){id}
    }"#).await;
    assert_eq!(result["errors"][0]["message"], "NO_PERMISSION", "{result}");
    assert!(state.db.get_all_chats().is_empty());
    let content = json!({"type":"MESSAGE","value":{"format":"PLAIN","items":[
        {"type":"FILE","attachment":{"id":"file","uri":"/fixture.txt","size":1}}
    ]}});
    let row = plain_rs::features::chat::messages::message_lifecycle::create_many(
        &state.db, &[(String::new(), "fixture".into())], &content.to_string(),
    ).unwrap().remove(0);
    for operation in [
        format!(r#"retryChatItem(id:"{}"){{id}}"#, row.id),
        format!(r#"forwardChatItem(id:"{}",targets:["channel:fixture"]){{id}}"#, row.id),
    ] {
        let result = channel_query(&state, &format!("mutation {{ {operation} }}")).await;
        assert_eq!(result["errors"][0]["message"], "NO_PERMISSION", "{result}");
        assert_eq!(state.db.get_all_chats().len(), 1);
    }
    server.shutdown().await;
}

#[tokio::test]
async fn chat_items_sort_before_paging_and_never_reverse_the_page() {
    let (_dir, schema) = fixture();
    let db = database(&schema);
    seed(db, "a", "me", "local", "", "hello world", T1);
    seed(db, "b", "local", "me", "", "hello world", T1);
    seed(db, "c", "me", "local", "", "hello world", T2);
    seed(db, "d", "me", "local", "", "other", T2);
    seed(db, "e", "me", "", "group", "hello world", T2);

    for (sort, expected) in [
        ("NEWEST_FIRST", json!([{"id":"c"}, {"id":"b"}])),
        ("OLDEST_FIRST", json!([{"id":"a"}, {"id":"b"}])),
    ] {
        let filter = json!("peer:local text:\"hello world\"");
        let response = query(&schema, &format!(
            "{{ chatItems(query:{filter},offset:0,limit:2,sortBy:{sort}){{id}} chatCount(query:{filter}) }}"
        )).await;
        assert_eq!(response["data"]["chatItems"], expected, "{response}");
        assert_eq!(response["data"]["chatCount"], 3, "{response}");
    }

    let response = query(&schema, r#"{chatItems(query:"",offset:2,limit:2,sortBy:NEWEST_FIRST){id}}"#).await;
    assert_eq!(response["data"]["chatItems"], json!([{"id":"c"}, {"id":"b"}]), "{response}");

    for document in [
        r#"{chatItems(query:"",offset:0,limit:2){id}}"#,
        r#"{chatItems(query:"latest:true",offset:0,limit:2,sortBy:NEWEST_FIRST){id}}"#,
        r#"{chatItems(query:"sort:desc",offset:0,limit:2,sortBy:OLDEST_FIRST){id}}"#,
        r#"{chatItems(query:"peer:",offset:0,limit:2,sortBy:NEWEST_FIRST){id}}"#,
        r#"{chatItems(query:"channel:",offset:0,limit:2,sortBy:NEWEST_FIRST){id}}"#,
        r#"{chatItems(query:"unknown:group",offset:0,limit:2,sortBy:NEWEST_FIRST){id}}"#,
        r#"{chatItems(query:"peer:local channel:group",offset:0,limit:2,sortBy:NEWEST_FIRST){id}}"#,
        r#"{chatItems(query:"",offset:-1,limit:2,sortBy:NEWEST_FIRST){id}}"#,
        r#"{chatRecords(query:"",offset:0,limit:2){id}}"#,
    ] {
        let response = query(&schema, document).await;
        assert!(response["errors"].is_array(), "{document}: {response}");
    }
}

#[tokio::test]
async fn chat_cost_history_anchor_is_scoped_and_pages_across_timestamp_ties() {
    let (_dir, schema) = fixture();
    let db = database(&schema);
    for id in ["a", "b", "c", "d", "e", "f"] {
        seed(db, id, "me", "local", "", "fixture", T1);
    }
    seed(db, "g", "me", "", "group", "fixture", T1);
    for (filter, expected) in [
        ("peer:local around:c", vec!["e", "d", "c", "b"]),
        ("peer:local before:c", vec!["b", "a"]),
        ("peer:local after:b", vec!["f", "e", "d", "c"]),
        ("peer:local around:g", vec![]),
        ("peer:local around:missing", vec![]),
        ("channel:group around:g", vec!["g"]),
    ] {
        let response = query(
            &schema,
            &format!(
                r#"{{ chatItems(query:"{filter}",offset:0,limit:4,sortBy:NEWEST_FIRST){{id}} }}"#
            ),
        )
        .await;
        let expected: Vec<_> = expected.iter().map(|id| json!({"id":id})).collect();
        assert_eq!(
            response["data"]["chatItems"],
            json!(expected),
            "{filter}: {response}"
        );
    }
    for filter in [
        "around:c",
        "peer:local around:",
        "peer:local before:b after:d",
        "peer:local channel:group around:c",
    ] {
        let response = query(
            &schema,
            &format!(
                r#"{{ chatItems(query:"{filter}",offset:0,limit:4,sortBy:NEWEST_FIRST){{id}} }}"#
            ),
        )
        .await;
        assert!(response["errors"].is_array(), "{filter}: {response}");
    }
}
