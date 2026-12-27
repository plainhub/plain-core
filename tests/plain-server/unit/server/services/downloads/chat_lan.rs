use super::{ServerState, enqueue, fixture, seed_chat, terminal};
use plain_libs::{
    axum::{
        Json, Router,
        body::Bytes,
        extract::ConnectInfo,
        http::HeaderMap,
        routing::{get, post},
    },
    crypto::{ed25519_generate, ed25519_sign},
    serde_json::{Value, json},
    utils::base64::base64_encode,
};
use plain_rs::infrastructure::{
    db::chat_store::{SaveMode, messages, peers},
    signature::SignaturePurpose,
    tls_identity::{self, ServerCertificate},
};
use std::{
    net::{SocketAddr, TcpListener},
    sync::{Arc, Mutex},
};

#[derive(Default)]
struct Calls {
    init: usize,
    files: Vec<SocketAddr>,
}

struct Source {
    proof: Arc<Mutex<Value>>,
    calls: Arc<Mutex<Calls>>,
    stop: tokio::sync::watch::Sender<bool>,
    server: tokio::task::JoinHandle<std::io::Result<()>>,
}

fn source(listener: &TcpListener, key: &[u8], size: usize) -> Source {
    let (cert, secret) = plain_libs::tls::generate_pem(&["localhost".into()]).unwrap();
    let tls = tls_identity::config(&cert, &secret).unwrap();
    let pin = ServerCertificate::from_pem(&cert).unwrap().sha256();
    let signed = json!([SignaturePurpose::PeerTlsCertificate, pin]).to_string();
    let proof = Arc::new(Mutex::new(json!({
        "tlsCertificateSha256":pin,
        "tlsCertificateSignature":ed25519_sign(key, signed.as_bytes()),
        "signaturePublicKey":base64_encode(&key[32..]),
    })));
    let calls = Arc::new(Mutex::new(Calls::default()));
    let init = calls.clone();
    let reply = proof.clone();
    let files = calls.clone();
    let data = Bytes::from(vec![42; size]);
    let router = Router::new()
        .route(
            "/init",
            post(move |headers: HeaderMap| {
                assert!(headers.contains_key("c-id"));
                init.lock().unwrap().init += 1;
                let value = reply.lock().unwrap().clone();
                async move { Json(value) }
            }),
        )
        .route(
            "/fs",
            get(
                move |ConnectInfo(addr): ConnectInfo<SocketAddr>, headers: HeaderMap| {
                    assert!(headers.contains_key("c-id"));
                    files.lock().unwrap().files.push(addr);
                    let data = data.clone();
                    async move { data }
                },
            ),
        );
    let (stop, receiver) = tokio::sync::watch::channel(false);
    let server = tokio::spawn(plain_libs::protocols::https::serve(
        listener.try_clone().unwrap(),
        router,
        tls,
        receiver,
        None,
        None,
    ));
    Source {
        proof,
        calls,
        stop,
        server,
    }
}

fn bind(state: &ServerState, listener: &TcpListener, public: &[u8]) {
    let mut peer = peers::get(&state.db, "peer").unwrap().unwrap();
    peer.ip = "127.0.0.1".into();
    peer.port = Some(listener.local_addr().unwrap().port());
    peer.public_key = base64_encode(public);
    peers::save(&state.db, &[peer], SaveMode::Update).unwrap();
}

async fn download(
    server: &crate::server::ContentServer,
    state: &ServerState,
    id: &str,
    size: usize,
) -> Option<Value> {
    seed_chat(state, id, size);
    enqueue(server, id, &[id]).await;
    terminal(state, id).await
}

#[tokio::test]
async fn reject_untrusted_proof_before_requesting_any_file() {
    let (_dir, server, state) = fixture();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let (key, public) = ed25519_generate();
    let upstream = source(&listener, &key, 3);
    let (generation, mut requests) = crate::test_support::HostRequests::connect(&state.host);
    let host = state.host.clone();
    let responder = tokio::spawn(async move {
        while let Some(call) = requests.recv().await {
            let result = match call["method"].as_str().unwrap() {
                "peerTransportCapabilities" => json!(["BLE"]),
                "peerTransportSocketCloseAll" => json!(true),
                method => panic!("Unexpected fallback to {method}"),
            };
            host.reply(generation, json!({"id":call["id"],"result":result}))
                .unwrap();
        }
    });
    bind(&state, &listener, &ed25519_generate().1);
    assert!(download(&server, &state, "wrong-key", 3).await.is_some());
    bind(&state, &listener, &public);
    let signed = upstream.proof.lock().unwrap().clone();
    for (id, proof) in [
        ("missing", json!({})),
        (
            "partial",
            json!({"tlsCertificateSha256":signed["tlsCertificateSha256"]}),
        ),
    ] {
        *upstream.proof.lock().unwrap() = proof;
        assert!(download(&server, &state, id, 3).await.is_some());
        assert!(
            messages::get(&state.db, id)
                .unwrap()
                .unwrap()
                .content
                .contains("fsid:")
        );
    }
    let old_pin = "01".repeat(32);
    let message = json!([SignaturePurpose::PeerTlsCertificate, old_pin]).to_string();
    *upstream.proof.lock().unwrap() = json!({
        "tlsCertificateSha256":old_pin,
        "tlsCertificateSignature":ed25519_sign(&key, message.as_bytes()),
    });
    assert!(download(&server, &state, "wrong-leaf", 3).await.is_some());
    let mut unpaired = peers::get(&state.db, "peer").unwrap().unwrap();
    unpaired.status = plain_rs::features::chat::enums::PeerStatus::Unpaired;
    peers::save(&state.db, &[unpaired], SaveMode::Update).unwrap();
    *upstream.proof.lock().unwrap() = signed;
    assert!(download(&server, &state, "unpaired", 3).await.is_some());
    state.host.disconnect(generation);
    responder.await.unwrap();
    let calls = upstream.calls.lock().unwrap();
    assert_eq!(calls.init, 4);
    assert!(calls.files.is_empty());
}

#[tokio::test]
#[ignore = "Wait beyond the former 30-second attachment expiry"]
async fn idle_attachment_binding_does_not_repeat_init() {
    let (_dir, server, state) = fixture();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let (key, public) = ed25519_generate();
    let upstream = source(&listener, &key, 3);
    bind(&state, &listener, &public);
    assert_eq!(download(&server, &state, "before-idle", 3).await, None);
    tokio::time::sleep(std::time::Duration::from_secs(31)).await;
    assert_eq!(download(&server, &state, "after-idle", 3).await, None);
    assert_eq!(download(&server, &state, "next", 3).await, None);
    let calls = upstream.calls.lock().unwrap();
    assert_eq!(calls.files.len(), 3);
    assert_eq!(calls.init, 1);
    assert_eq!(calls.files[1], calls.files[2]);
}

#[tokio::test]
async fn removing_or_unpairing_a_peer_discards_the_attachment_binding() {
    let (_dir, server, state) = fixture();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let (key, public) = ed25519_generate();
    let upstream = source(&listener, &key, 3);
    bind(&state, &listener, &public);
    let peer = peers::get(&state.db, "peer").unwrap().unwrap();
    assert_eq!(download(&server, &state, "initial", 3).await, None);
    for (action, expected) in [("unpairPeer", 2), ("deletePeer", 3)] {
        let result = server
            .native_graphql()
            .unwrap()
            .execute(plain_graphql::Request::new(format!(
                r#"mutation {{ {action}(peerId:"peer") }}"#
            )))
            .await;
        assert!(result.errors.is_empty(), "{:?}", result.errors);
        assert!(
            peers::get(&state.db, "peer")
                .unwrap()
                .is_none_or(|p| !p.is_paired())
        );
        peers::save(&state.db, std::slice::from_ref(&peer), SaveMode::Upsert).unwrap();
        assert_eq!(download(&server, &state, action, 3).await, None);
        assert_eq!(upstream.calls.lock().unwrap().init, expected);
    }
}

#[tokio::test]
async fn reuse_pinned_connection_and_rebind_after_changes() {
    let (_dir, server, state) = fixture();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let (key, public) = ed25519_generate();
    let first = source(&listener, &key, 3);
    bind(&state, &listener, &public);
    for id in ["one", "two", "three"] {
        assert_eq!(download(&server, &state, id, 3).await, None);
    }
    {
        let calls = first.calls.lock().unwrap();
        assert_eq!(calls.files.len(), 3);
        assert!(calls.files.iter().all(|addr| addr == &calls.files[0]));
        assert_eq!(calls.init, 1);
    }
    first.stop.send(true).unwrap();
    first.server.await.unwrap().unwrap();
    let rotated = source(&listener, &key, 3);
    assert_eq!(download(&server, &state, "rotated", 3).await, None);
    assert_eq!(rotated.calls.lock().unwrap().init, 1);
    rotated.stop.send(true).unwrap();
    rotated.server.await.unwrap().unwrap();
    let replacement = source(&listener, &key, 3);
    let current = replacement.proof.lock().unwrap().clone();
    *replacement.proof.lock().unwrap() = rotated.proof.lock().unwrap().clone();
    assert!(download(&server, &state, "stale-proof", 3).await.is_some());
    assert!(replacement.calls.lock().unwrap().files.is_empty());
    *replacement.proof.lock().unwrap() = current;
    assert_eq!(download(&server, &state, "recovered", 3).await, None);
    assert_eq!(replacement.calls.lock().unwrap().init, 2);
    let other = TcpListener::bind("127.0.0.1:0").unwrap();
    let moved = source(&other, &key, 3);
    bind(&state, &other, &public);
    let (a, b) = tokio::join!(
        download(&server, &state, "moved-1", 3),
        download(&server, &state, "moved-2", 3)
    );
    assert_eq!((a, b), (None, None));
    assert_eq!(moved.calls.lock().unwrap().init, 1);
    bind(&state, &other, &ed25519_generate().1);
    assert!(download(&server, &state, "changed", 3).await.is_some());
    let calls = moved.calls.lock().unwrap();
    assert_eq!(calls.init, 2);
    assert_eq!(calls.files.len(), 2);
}

#[tokio::test]
#[ignore = "Loopback chat download throughput"]
async fn lan_throughput() {
    let (_dir, server, state) = fixture();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let (key, public) = ed25519_generate();
    let size = 8 * 1024 * 1024;
    let upstream = source(&listener, &key, size);
    bind(&state, &listener, &public);
    assert_eq!(download(&server, &state, "warm", size).await, None);
    let start = std::time::Instant::now();
    for index in 0..8 {
        assert_eq!(
            download(&server, &state, &format!("file-{index}"), size).await,
            None
        );
    }
    let elapsed = start.elapsed();
    let calls = upstream.calls.lock().unwrap();
    eprintln!(
        "64 MiB in {elapsed:?}, {:.2} MiB/s, including warmup: {} init, {} files, {} file connections",
        64.0 / elapsed.as_secs_f64(),
        calls.init,
        calls.files.len(),
        calls
            .files
            .iter()
            .collect::<std::collections::HashSet<_>>()
            .len()
    );
}
