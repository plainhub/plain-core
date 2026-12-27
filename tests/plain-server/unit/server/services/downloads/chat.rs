#![cfg(feature = "http_transport")]

use plain_libs::serde_json::{Value, json};
use plain_rs::runtime::Runtime as ServerState;
use std::sync::Arc;

fn fixture() -> (
    plain_libs::temporary::TempDir,
    crate::server::ContentServer,
    ServerState,
) {
    let dir = plain_libs::temporary::tempdir().unwrap();
    let prefs =
        Arc::new(plain_rs::features::prefs::Prefs::load(&dir.path().join("system.json")).unwrap());
    let server = crate::server::ContentServer::start(
        dir.path(),
        &plain_libs::utils::base64::base64_encode(&[1; 32]),
        prefs,
    )
    .unwrap();
    let state = server.runtime_state().core;
    let mut peer = plain_rs::infrastructure::db::DPeer::new(
        "peer",
        "fixture",
        "",
        Some(443),
        plain_rs::features::chat::enums::DeviceType::Phone,
    );
    peer.key = plain_libs::utils::base64::base64_encode(&[7; 32]);
    peer.status = plain_rs::features::chat::enums::PeerStatus::Paired;
    plain_rs::infrastructure::db::chat_store::peers::save(
        &state.db,
        &[peer],
        plain_rs::infrastructure::db::chat_store::SaveMode::Insert,
    )
    .unwrap();
    (dir, server, state)
}
use plain_rs::infrastructure::transport::http_response::Context as ResponseContext;

struct BleFileFixture {
    client_id: String,
    public_key: String,
    pending_confirmation: bool,
    confirmed: bool,
}

impl BleFileFixture {
    const CONNECTION_ID: &str = "file-fixture";

    fn new(state: &ServerState) -> Self {
        let keypair = plain_rs::features::prefs::security::ensure_signing_keypair(&state.prefs).unwrap();
        Self {
            client_id: state.native_client_id().unwrap(),
            public_key: plain_libs::utils::base64::base64_encode(
                &plain_libs::crypto::ed25519_public_from_keypair(&keypair).unwrap(),
            ),
            pending_confirmation: false,
            confirmed: false,
        }
    }

    fn exchange(
        &mut self,
        params: &Value,
        file: impl FnOnce(plain_rs::infrastructure::protocols::ble::HttpRequest, ResponseContext) -> Value,
    ) -> Value {
        assert_eq!(params["clientId"], "peer");
        if params.get("confirmConnection").is_some() {
            assert_eq!(params, &json!({"clientId":"peer","request":"","confirmConnection":Self::CONNECTION_ID}));
            assert!(self.pending_confirmation);
            self.pending_confirmation = false;
            self.confirmed = true;
            return json!({"response":""});
        }

        let wire = plain_libs::utils::base64::base64_decode(params["request"].as_str().unwrap());
        let request = plain_rs::infrastructure::protocols::ble::HttpRequest::decode(&wire).unwrap();
        assert_eq!(request.header_value("c-id"), Some(self.client_id.as_bytes()));
        if request.method == "POST" {
            assert_eq!(params.as_object().unwrap().len(), 2);
            assert_eq!(request.target, "/peer_graphql");
            assert!(request.header_value("c-cid").is_none());
            assert!(!self.pending_confirmation);
            let plain = plain_rs::infrastructure::transport::http_request::decrypt_raw(
                &[7; 32], "POST", "/peer_graphql", &request.body,
            ).unwrap();
            let signed: plain_rs::infrastructure::transport::graphql_request::SignedEnvelope =
                plain_libs::serde_json::from_slice(&plain).unwrap();
            assert_eq!(signed.query, "{ __typename }");
            assert!(signed.variables.is_empty());
            assert!(plain_rs::infrastructure::transport::graphql_request::RequestId::parse(&signed.request_id).is_some());
            assert!(plain_libs::crypto::ed25519_verify(
                &self.public_key, &signed.signing_bytes(None, "peer"), &signed.signature,
            ));
            let body = ResponseContext::new(&request.body)
                .encrypt(&[7; 32], br#"{"data":{"__typename":"Query"}}"#)
                .unwrap();
            let reply = plain_rs::infrastructure::protocols::ble::HttpResponse {
                status: 200, headers: vec![], body: &body,
            }.encode().unwrap();
            self.pending_confirmation = true;
            self.confirmed = false;
            return json!({
                "response":plain_libs::utils::base64::base64_encode(&reply),
                "connectionId":Self::CONNECTION_ID,
            });
        }
        assert!(self.confirmed && !self.pending_confirmation);
        assert_eq!(params.as_object().unwrap().len(), 3);
        assert_eq!(params["connectionId"], Self::CONNECTION_ID);
        assert!(request.body.is_empty());
        let mut reply = file(request, ResponseContext::new(&wire));
        reply["connectionId"] = Self::CONNECTION_ID.into();
        reply
    }
}

fn file_reply(binding: ResponseContext, offset: usize, total: usize, bytes: &[u8], token: &[u8; 32]) -> Value {
    let (status, headers) = if total == 0 {
        (200, Vec::new())
    } else {
        let range = format!("bytes {offset}-{}/{total}", offset + bytes.len() - 1);
        (206, vec![("content-range".into(), range.into_bytes())])
    };
    let reply = plain_rs::infrastructure::protocols::ble::HttpResponse {
        status, headers, body: bytes,
    }.encode().unwrap();
    json!({"response": plain_libs::utils::base64::base64_encode(&binding.encrypt_with_aad(token, &reply).unwrap())})
}

fn seed_chat(state: &ServerState, id: &str, size: usize) {
    let row=plain_rs::infrastructure::db::DChat::new("peer","me","",&json!({"type":"MESSAGE","value":{"format":"PLAIN","items":[{"type":"FILE","attachment":{"id":id,"uri":format!("fsid:{id}"),"fileName":"fixture.bin","size":size}}]}}).to_string());
    let mut row = row;
    row.id = id.into();
    state.db.insert_chat(&row).unwrap();
}
async fn enqueue(
    server: &crate::server::ContentServer,
    message_id: &str,
    file_ids: &[&str],
) -> String {
    let response = server.native_graphql().unwrap().execute(plain_graphql::Request::new(
        "mutation($input: DownloadInput!) { createDownload(input: $input) { id } }"
    ).variables(plain_graphql::Variables::from_json(json!({"input":{"chat":{"messageId":message_id,"peerId":"peer","fileIds":file_ids}}})))).await;
    assert!(response.errors.is_empty(), "{:?}", response.errors);
    response.data.into_json().unwrap()["createDownload"]["id"]
        .as_str()
        .unwrap()
        .into()
}

async fn terminal(state: &ServerState, message_id: &str) -> Option<Value> {
    tokio::time::timeout(std::time::Duration::from_secs(5), async {
        loop {
            let row = state.downloads.snapshot().into_iter().find(|row| matches!(&row.source, plain_rs::features::downloads::Source::Chat {message_id: id, ..} if id == message_id));
            if let Some(row) = row {
                if row.status == plain_rs::features::downloads::Status::Completed { return None; }
                if matches!(row.status, plain_rs::features::downloads::Status::Failed | plain_rs::features::downloads::Status::Partial) { return Some(plain_libs::serde_json::to_value(row).unwrap()); }
            }
            tokio::task::yield_now().await;
        }
    }).await.unwrap()
}

#[tokio::test]
async fn root_ble_chunks_commit_exact_bytes_and_reject_short_and_overlong_reads() {
    let (dir, server, state) = fixture();
    let payload = Arc::new((0..16384).map(|n| (n % 251) as u8).collect::<Vec<_>>());
    let (generation, mut requests) = crate::test_support::HostRequests::connect(&state.host);
    let host = state.host.clone();
    let data = payload.clone();

    let mut ble = BleFileFixture::new(&state);
    let responder = tokio::spawn(async move {
        while let Some(request) = requests.recv().await {
            let result = match request["method"].as_str().unwrap() {
                "peerTransportCapabilities" => json!(["BLE"]),
                "bleHttpExchange" => ble.exchange(&request["params"], |file_request, key| {
                    let (file_id, offset, length) = file_exchange_fields(&file_request);
                    assert_eq!(length, 8192);
                    let offset = offset as usize;
                    let id = file_id.as_str();
                    let bytes = if matches!(id, "sql-failure" | "wrong-key" | "wrong-range") {
                        b"new".as_slice()
                    } else if id == "empty" {
                        &[]
                    } else if id == "short" {
                        b"short".as_slice()
                    } else if id == "overlong" {
                        b"overlong".as_slice()
                    } else {
                        assert!(offset < data.len(), "Redundant EOF request");
                        &data[offset..data.len().min(offset + 8192)]
                    };
                    let total = if id == "exact" { data.len() } else { bytes.len() };
                    let start = if id == "wrong-range" { 1 } else { offset };
                    file_reply(key, start, total, bytes, if id == "wrong-key" { &[9; 32] } else { &[7; 32] })
                }),
                "peerTransportSocketCloseAll" => json!(true),
                _ => panic!("{request}"),
            };
            host.reply(generation, json!({"id":request["id"],"result":result}))
                .unwrap();
        }
    });
    seed_chat(&state, "exact", payload.len());
    let mut events = state.events.subscribe();
    let native = server.native_graphql().unwrap();
    let download_id = enqueue(&server, "exact", &["exact"]).await;

    assert!(terminal(&state, "exact").await.is_none());
    tokio::time::timeout(std::time::Duration::from_secs(5), async {
        let mut updated = false;
        let mut completed = false;
        while !updated || !completed {
            let event = events.recv().await.unwrap();
            if !matches!(
                event.event_type,
                plain_rs::features::chat::events::WS_MESSAGE_UPDATED
                    | plain_rs::features::chat::events::WS_DOWNLOAD_PROGRESS
            ) {
                continue;
            }
            let payload: Value = plain_libs::serde_json::from_str(&event.payload).unwrap();
            if event.event_type == plain_rs::features::chat::events::WS_MESSAGE_UPDATED
                && payload[0]["id"] == "exact"
            {
                let content: Value =
                    plain_libs::serde_json::from_str(payload[0]["content"].as_str().unwrap())
                        .unwrap();
                assert!(
                    content["value"]["items"][0]["attachment"]["uri"]
                        .as_str()
                        .unwrap()
                        .starts_with("fid:")
                );
                updated = true;
            }
            if event.event_type == plain_rs::features::chat::events::WS_DOWNLOAD_PROGRESS {
                assert_eq!(payload, true);
                completed = state.downloads.snapshot().iter().any(|task| {
                    task.id == download_id
                        && task.status == plain_rs::features::downloads::Status::Completed
                });
            }
        }
    })
    .await
    .unwrap();
    let response = native.execute(plain_graphql::Request::new("{ downloads { id status downloadedBytes source { ... on ChatDownloadSource { messageId fileIds } } } }")).await;
    assert!(response.errors.is_empty(), "{:?}", response.errors);
    let projected = response.data.into_json().unwrap();
    assert_eq!(projected["downloads"][0]["id"], download_id);
    assert_eq!(projected["downloads"][0]["status"], "COMPLETED");
    assert_eq!(
        projected["downloads"][0]["source"]["fileIds"],
        json!(["exact"])
    );

    let chat = plain_rs::infrastructure::db::chat_store::messages::get(&state.db, "exact")
        .unwrap()
        .unwrap();
    let content: Value = plain_libs::serde_json::from_str(&chat.content).unwrap();
    let uri = content["value"]["items"][0]["attachment"]["uri"].as_str().unwrap();
    assert!(uri.starts_with("fid:"));
    let hash = uri[4..].split('.').next().unwrap();
    let record = state.db.app_file_get(hash).unwrap().unwrap();
    assert_eq!(
        std::fs::read(dir.path().join(record.real_path)).unwrap(),
        *payload
    );
    seed_chat(&state, "empty", 0);
    enqueue(&server, "empty", &["empty"]).await;
    assert!(terminal(&state, "empty").await.is_none());
    for (id, size) in [("wrong-range", 3), ("wrong-key", 3), ("short", 20), ("overlong", 3)] {
        seed_chat(&state, id, size);
        enqueue(&server, id, &[id]).await;
        let row = terminal(&state, id).await.unwrap();
        assert_eq!(row["status"], "FAILED");
        if id == "wrong-range" {
            assert_eq!(row["downloadedBytes"], 0);
        }
        if id == "wrong-key" {
            assert_eq!(row["downloadedBytes"], 0);
            assert!(row["error"].as_str().unwrap().contains("Invalid encrypted HTTP reply"));
        }
        assert_eq!(
            std::fs::read_dir(dir.path().join("attachment-transfers"))
                .unwrap()
                .count(),
            0
        );
        let row = plain_rs::infrastructure::db::chat_store::messages::get(&state.db, id)
            .unwrap()
            .unwrap();
        assert!(row.content.contains("fsid:"));
    }
    seed_chat(&state, "sql-failure", 3);
    state.db.with_conn(|connection| connection.execute_batch("CREATE TRIGGER reject_download BEFORE INSERT ON app_files BEGIN SELECT RAISE(ABORT,'controlled import failure'); END;")).unwrap();
    enqueue(&server, "sql-failure", &["sql-failure"]).await;
    let failed = terminal(&state, "sql-failure").await.unwrap();
    assert_eq!(failed["status"], "FAILED");
    assert!(
        failed["error"]
            .as_str()
            .unwrap()
            .contains("controlled import failure")
    );
    let row = plain_rs::infrastructure::db::chat_store::messages::get(&state.db, "sql-failure")
        .unwrap()
        .unwrap();
    assert!(row.content.contains("fsid:sql-failure"));
    assert_eq!(
        std::fs::read_dir(dir.path().join("attachment-transfers"))
            .unwrap()
            .count(),
        0
    );
    server.shutdown().await;
    state.host.disconnect(generation);
    responder.abort();
}

#[tokio::test]
async fn explicit_download_retry_roots_probe_open_transport_and_commit_exact_bytes() {
    use plain_rs::infrastructure::transport::router::{Outcome, TransportType};
    use std::sync::atomic::{AtomicUsize, Ordering};
    for kind in ["FILE", "IMAGE"] {
        let payload = if kind == "IMAGE" {
            plain_libs::utils::base64::base64_decode_checked("iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mP8/x8AAwMCAO+a7X8AAAAASUVORK5CYII=").unwrap()
        } else {
            b"abc".to_vec()
        };
        let (dir, server, state) = fixture();
        let peer = plain_rs::infrastructure::db::chat_store::peers::get(&state.db, "peer")
            .unwrap()
            .unwrap();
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

        let exchanges = Arc::new(AtomicUsize::new(0));
        let count = exchanges.clone();
        let response_bytes = payload.clone();
        let mut ble = BleFileFixture::new(&state);
        let responder = tokio::spawn(async move {
            while let Some(request) = requests.recv().await {
                let result = match request["method"].as_str().unwrap() {
                    "peerTransportCapabilities" => json!(["BLE"]),
                    "bleHttpExchange" => ble.exchange(&request["params"], |file_request, key| {
                        let (file_id, offset, _) = file_exchange_fields(&file_request);
                        assert_eq!(file_id, "retry");
                        assert_eq!(offset, 0);
                        count.fetch_add(1, Ordering::SeqCst);
                        file_reply(key, 0, response_bytes.len(), &response_bytes, &[7; 32])
                    }),
                    "peerTransportSocketCloseAll" => json!(true),
                    _ => panic!("{request}"),
                };
                host.reply(generation, json!({"id":request["id"],"result":result}))
                    .unwrap();
            }
        });
        seed_chat(&state, "retry", payload.len());
        if kind == "IMAGE" {
            let mut row =
                plain_rs::infrastructure::db::chat_store::messages::get(&state.db, "retry")
                    .unwrap()
                    .unwrap();
            let mut content: Value = plain_libs::serde_json::from_str(&row.content).unwrap();
            content["value"]["items"][0]["type"] = json!("IMAGE");
            content["value"]["items"][0]["attachment"]["fileName"] = json!("fixture.png");
            row.content = content.to_string();
            plain_rs::infrastructure::db::chat_store::messages::save(
                &state.db,
                &[row],
                plain_rs::infrastructure::db::chat_store::SaveMode::Update,
            )
            .unwrap();
        }
        let id = enqueue(&server, "retry", &["retry"]).await;
        let failed = terminal(&state, "retry").await.unwrap();
        assert_eq!(
            failed["error"],
            "All peer transports unavailable or temporarily blocked"
        );
        assert_eq!(exchanges.load(Ordering::SeqCst), 0);
        let native = server.native_graphql().unwrap();
        let response = native
            .execute(plain_graphql::Request::new(format!(
                "mutation {{ retryDownload(id:{}) }}",
                json!(id)
            )))
            .await;
        assert!(response.errors.is_empty(), "{:?}", response.errors);
        assert!(terminal(&state, "retry").await.is_none());
        assert_eq!(exchanges.load(Ordering::SeqCst), 1);
        let chat = plain_rs::infrastructure::db::chat_store::messages::get(&state.db, "retry")
            .unwrap()
            .unwrap();
        let content: Value = plain_libs::serde_json::from_str(&chat.content).unwrap();
        let uri = content["value"]["items"][0]["attachment"]["uri"].as_str().unwrap();
        let hash = uri.strip_prefix("fid:").unwrap().split('.').next().unwrap();
        let record = state.db.app_file_get(hash).unwrap().unwrap();
        assert_eq!(
            std::fs::read(dir.path().join(record.real_path)).unwrap(),
            payload
        );
        state.host.disconnect(generation);
        responder.abort();
        server.shutdown().await;
    }
}

#[tokio::test]
async fn grouped_files_and_images_retry_only_failed_attachments_and_preserve_completed_imports() {
    for kind in ["FILE", "IMAGE"] {
        let (directory, server, state) = fixture();
        let row = plain_rs::infrastructure::db::DChat::new(
            "peer",
            "me",
            "",
            &json!({"type":"MESSAGE","value":{"format":"PLAIN","items":[
                {"type":kind,"attachment":{"id":"first","uri":"fsid:first","fileName":"first.bin","size":3}},
                {"type":kind,"attachment":{"id":"second","uri":"fsid:second","fileName":"second.bin","size":3}}
            ]}})
            .to_string(),
        );
        state.db.insert_chat(&row).unwrap();
        let calls = Arc::new(std::sync::Mutex::new(Vec::<String>::new()));
        let observed = calls.clone();
        let (generation, mut requests) = crate::test_support::HostRequests::connect(&state.host);
        let host = state.host.clone();

        let mut ble = BleFileFixture::new(&state);
        let responder = tokio::spawn(async move {
            let mut fail_second = true;
            while let Some(request) = requests.recv().await {
                let result = match request["method"].as_str().unwrap() {
                    "peerTransportCapabilities" => json!(["BLE"]),
                    "bleHttpExchange" => ble.exchange(&request["params"], |file_request, key| {
                        let (file_id, offset, _) = file_exchange_fields(&file_request);
                        assert_eq!(offset, 0);
                        observed.lock().unwrap().push(file_id.clone());
                        let bytes: &[u8] = match file_id.as_str() {
                            "first" => b"one",
                            "second" if fail_second => {
                                fail_second = false;
                                b"t"
                            }
                            "second" => b"two",
                            _ => panic!("Unexpected attachment {file_id}"),
                        };
                        file_reply(key, 0, 3, bytes, &[7; 32])
                    }),
                    "peerTransportSocketCloseAll" => json!(true),
                    _ => panic!("{request}"),
                };
                host.reply(generation, json!({"id":request["id"],"result":result}))
                    .unwrap();
            }
        });
        let id = enqueue(&server, &row.id, &["first", "second"]).await;
        let partial = terminal(&state, &row.id).await.unwrap();
        assert_eq!(partial["status"], "PARTIAL");
        assert_eq!(partial["doneFiles"], 1);
        assert_eq!(partial["downloadedBytes"], 3);
        let imported = plain_rs::infrastructure::db::chat_store::messages::get(&state.db, &row.id)
            .unwrap()
            .unwrap();
        let content: Value = plain_libs::serde_json::from_str(&imported.content).unwrap();
        let first_uri = content["value"]["items"][0]["attachment"]["uri"]
            .as_str()
            .unwrap()
            .to_owned();
        assert!(first_uri.starts_with("fid:"));
        assert_eq!(content["value"]["items"][1]["attachment"]["uri"], "fsid:second");
        let response = server
            .native_graphql()
            .unwrap()
            .execute(
                plain_graphql::Request::new("mutation($id: ID!) { retryDownload(id: $id) }")
                    .variables(plain_graphql::Variables::from_json(json!({"id":id}))),
            )
            .await;
        assert!(response.errors.is_empty(), "{:?}", response.errors);
        assert_eq!(response.data.into_json().unwrap()["retryDownload"], true);
        assert!(terminal(&state, &row.id).await.is_none());
        assert_eq!(*calls.lock().unwrap(), ["first", "second", "second"]);
        let imported = plain_rs::infrastructure::db::chat_store::messages::get(&state.db, &row.id)
            .unwrap()
            .unwrap();
        let content: Value = plain_libs::serde_json::from_str(&imported.content).unwrap();
        assert_eq!(content["value"]["items"][0]["attachment"]["uri"], first_uri);
        for (index, bytes) in [b"one", b"two"].iter().enumerate() {
            let uri = content["value"]["items"][index]["attachment"]["uri"].as_str().unwrap();
            let hash = uri.strip_prefix("fid:").unwrap().split('.').next().unwrap();
            let file = state.db.app_file_get(hash).unwrap().unwrap();
            assert_eq!(
                std::fs::read(directory.path().join(file.real_path)).unwrap(),
                *bytes
            );
        }
        let completed = &state.downloads.snapshot()[0];
        assert_eq!(completed.id, id);
        assert_eq!(
            (
                completed.total_files,
                completed.done_files,
                completed.downloaded_bytes
            ),
            (2, 2, 6)
        );
        assert_eq!(
            std::fs::read_dir(directory.path().join("attachment-transfers"))
                .unwrap()
                .count(),
            0
        );
        server.shutdown().await;
        state.host.disconnect(generation);
        responder.abort();
    }
}

fn file_exchange_fields(request: &plain_rs::infrastructure::protocols::ble::HttpRequest) -> (String, u64, u64) {
    assert_eq!(request.method, "GET");
    let target = plain_libs::protocols::http_client::Url::parse(&format!("http://localhost{}", request.target)).unwrap();
    assert_eq!(target.path(), "/fs");
    let query: std::collections::HashMap<_, _> = target.query_pairs().collect();
    assert_eq!(query.get("action").unwrap(), "DOWNLOAD");
    let range = std::str::from_utf8(request.header_value("range").unwrap()).unwrap();
    let (first, last) = range.strip_prefix("bytes=").unwrap().split_once('-').unwrap();
    let first: u64 = first.parse().unwrap();
    let last: u64 = last.parse().unwrap();
    (query["id"].to_string(), first, last - first + 1)
}

#[path = "chat_channel.rs"]
mod channel;

#[path = "chat_lan.rs"]
mod lan;
