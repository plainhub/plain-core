#![cfg(feature = "http_transport")]

use crate::server::ContentServer;
use plain_rs::features::chat::enums::DeviceType;
use plain_rs::features::chat::enums::PeerStatus;
use plain_rs::infrastructure::db::DPeer;
use plain_rs::infrastructure::db::chat_store::SaveMode;
use plain_rs::infrastructure::db::chat_store::peers;
use plain_libs::serde_json::json;
use std::sync::Arc;
use tokio::io::{AsyncReadExt, AsyncWriteExt};

fn root(id: &str) -> (plain_libs::temporary::TempDir, ContentServer, Vec<u8>, String) {
    let dir = plain_libs::temporary::tempdir().unwrap();
    let prefs =
        Arc::new(plain_rs::features::prefs::Prefs::load(&dir.path().join("system.json")).unwrap());
    prefs.set("client_id", id).unwrap();
    prefs.set("wifi_aware_enabled", true).unwrap();
    let (kp, _pk) = plain_libs::crypto::ed25519_generate();
    prefs
        .set(
            "signature_private_key",
            plain_libs::utils::base64::base64_encode(&kp[..32]),
        )
        .unwrap();
    let token = plain_libs::utils::base64::base64_encode(&[3; 32]);
    let server = ContentServer::start(dir.path(), &token, prefs).unwrap();
    (dir, server, kp.to_vec(), token)
}
fn peer(id: &str, port: u16, pk: &[u8], ip: &str) -> DPeer {
    let mut row = DPeer::new(id, id, ip, Some(port), DeviceType::Phone);
    row.status = PeerStatus::Paired;
    row.key = plain_libs::utils::base64::base64_encode(&[7; 32]);
    row.public_key = plain_libs::utils::base64::base64_encode(pk);
    row
}
async fn public(server: &ContentServer) -> u16 {
    let (cert_pem, cert_key) = plain_libs::tls::generate_pem(&["localhost".into()]).unwrap();
    server
        .start_public(
            0,
            0,
            cert_pem,
            cert_key,
        )
        .await
        .unwrap()
        .1
}
#[tokio::test]
async fn aware_host_only_moves_raw_socket_bytes_rust_performs_tls_crypto_and_graphql() {
    let (_a, a, kp, _) = root("706c6169-fdbb-865c-ab5a-2260e9b9f142");
    let (_b, b, bkp, _) = root("706c6169-e28a-8959-996d-cc20540e4c47");
    let port = public(&b).await;
    let remote = peer("706c6169-e28a-8959-996d-cc20540e4c47", port, &bkp[32..], "");
    let state = a.runtime_state();
    peers::save(&state.db, &[remote.clone()], SaveMode::Insert).unwrap();
    peers::save(
        &b.runtime_state().db,
        &[peer("706c6169-fdbb-865c-ab5a-2260e9b9f142", 443, &kp[32..], "")],
        SaveMode::Insert,
    )
    .unwrap();
    let (generation, mut requests) = state.host.connect();
    let host = state.host.clone();
    let closed = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let observed = closed.clone();
    let responder = tokio::spawn(async move {
        type Reader = Arc<tokio::sync::Mutex<tokio::net::tcp::OwnedReadHalf>>;
        type Writer = Arc<tokio::sync::Mutex<tokio::net::tcp::OwnedWriteHalf>>;
        let mut sockets: std::collections::HashMap<String, (Reader, Writer)> = Default::default();
        while let Some(request) = requests.recv().await {
            let token = request["params"]["token"]
                .as_str()
                .unwrap_or_default()
                .to_string();
            match request["method"].as_str().unwrap() {
                "systemCapabilities" => {
                    host.reply(
                        generation,
                        json!({"id":request["id"],"result":["WIFI_AWARE"]}),
                    )
                    .unwrap();
                }
                "peerStartAware" | "peerStopAware" => {
                    host.reply(generation, json!({"id":request["id"],"result":true}))
                        .unwrap();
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

                    let (read, write) = tokio::net::TcpStream::connect(("127.0.0.1", port))
                        .await
                        .unwrap()
                        .into_split();
                    sockets.insert(
                        token,
                        (
                            Arc::new(tokio::sync::Mutex::new(read)),
                            Arc::new(tokio::sync::Mutex::new(write)),
                        ),
                    );
                    host.reply(generation, json!({"id":request["id"],"result":true}))
                        .unwrap();
                }
                "peerTransportSocketRead" => {
                    let reader = sockets[&token].0.clone();
                    let host = host.clone();
                    tokio::spawn(async move {
                        let mut bytes =
                            vec![0; request["params"]["length"].as_u64().unwrap() as usize];
                        let n = tokio::time::timeout(
                            std::time::Duration::from_millis(200),
                            reader.lock().await.read(&mut bytes),
                        )
                        .await;
                        let value = match n {
                            Ok(Ok(n)) => {
                                json!({"eof":n==0,"bytes":plain_libs::utils::base64::base64_encode(&bytes[..n])})
                            }
                            _ => json!({"eof":false,"bytes":null}),
                        };
                        host.reply(generation, json!({"id":request["id"],"result":value}))
                            .unwrap();
                    });
                }
                "peerTransportSocketWrite" => {
                    let bytes = plain_libs::utils::base64::base64_decode(
                        request["params"]["bytes"].as_str().unwrap(),
                    );
                    sockets[&token]
                        .1
                        .lock()
                        .await
                        .write_all(&bytes)
                        .await
                        .unwrap();
                    host.reply(generation, json!({"id":request["id"],"result":bytes.len()}))
                        .unwrap();
                }
                "peerTransportSocketClose" => {
                    sockets.remove(&token);
                    observed.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                    host.reply(generation, json!({"id":request["id"],"result":true}))
                        .unwrap();
                }
                "peerTransportSocketCloseAll" => {
                    sockets.clear();
                    host.reply(generation, json!({"id":request["id"],"result":true}))
                        .unwrap();
                }
                _ => panic!("{request}"),
            }
        }
    });
    let wire = plain_rs::infrastructure::transport::contract::peer_request(
        "query { __typename }",
        json!({}),
    )
    .unwrap();
    let result = tokio::time::timeout(
        std::time::Duration::from_secs(10),
        plain_rs::features::services::peers::peer_sdk::aware_send(
            &state,
            &plain_rs::infrastructure::transport::contract::PeerDispatch {
                peer: &remote, client_id: &state.native_client_id().unwrap(), channel_id: "",
                key: &[7; 32], signing_key: &kp, message_id: None,
            },
            &wire,
        ),
    )
    .await
    .unwrap()
    .unwrap();
    assert_eq!(result["data"]["__typename"], "Query");
    tokio::time::timeout(std::time::Duration::from_secs(2), async {
        while closed.load(std::sync::atomic::Ordering::SeqCst) == 0 {
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap();
    a.shutdown().await;
    state.host.disconnect(generation);
    responder.abort();
    b.shutdown().await;
}
#[tokio::test]
async fn ble_incoming_file_uses_root_encrypted_fid_and_eof_without_native_http_bridge() {
    let (dir, server, _, _token) = root(&plain_rs::features::client_identity::generate());
    let state = server.runtime_state();
    let imported = plain_rs::features::chat::attachments::app_file_store::import_bytes(
        &state.db,
        dir.path(),
        b"actual bytes",
        "text/plain",
    )
    .unwrap();
    let encrypted = plain_rs::features::files::resource_link::seal(
        &plain_rs::features::files::resource_link::Scope::Session(
            state.native_client_id().unwrap(),
        ),
        &plain_libs::utils::base64::base64_decode(&state.native_url_token().unwrap()),
        &plain_rs::features::files::resource_link::Resource::reference(&format!(
            "fid:{}",
            imported.fid_suffix
        )),
    )
    .unwrap();
    let reader = peer("706c6169-89f1-81c6-8bc7-6b67c2ffa178", 443, &[8; 32], "");
    let key = reader.chat_key().unwrap();
    peers::save(&state.db, std::slice::from_ref(&reader), SaveMode::Insert).unwrap();
    for (offset, length, expected_status, expected) in [
        (0, 6, 206, b"actual".as_slice()),
        (6, 8192, 206, b" bytes".as_slice()),
        (12, 8192, 416, b"".as_slice()),
    ] {
        let query = plain_rs::features::services::peers::peer_address::download_query(&encrypted);
        let request = plain_rs::infrastructure::protocols::ble::HttpRequest::new("GET", format!("/fs?{query}"), vec![])
            .header("c-id", &reader.id)
            .header("range", format!("bytes={offset}-{}", offset + length - 1))
        .encode()
        .unwrap();
        let bytes = crate::http::ble::dispatch(state.clone(), &request)
            .await
            .unwrap();
        let bytes = plain_rs::infrastructure::transport::http_response::Context::new(&request)
            .decrypt_with_aad(&key, &bytes).unwrap();
        let reply = plain_rs::infrastructure::protocols::ble::HttpResponse::decode(&bytes).unwrap();
        let (status, body) = (reply.status, reply.body);
        assert_eq!(status, expected_status);
        assert_eq!(body, expected);
    }
    assert!(!state.host.connected());
    server.shutdown().await;
}
