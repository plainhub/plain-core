use crate::server::ContentServer;
use plain_libs::utils::base64::base64_encode;
use plain_rs::{
    features::{
        chat::enums::{DeviceType, PeerStatus},
        prefs::Prefs,
        record_id,
        services::{discovery::mdns_runtime::TEST_LOCK, peers::peer_transport},
    },
    infrastructure::{
        db::{
            DPeer,
            chat_store::{SaveMode, peers},
        },
        transport::contract::chat_item_request,
    },
};
use std::{path::Path, sync::Arc, time::Duration};
use tokio::{
    io::{duplex, split},
    sync::watch,
    time::timeout,
};

fn fixture(path: &Path, id: &str, seed: u8) -> (ContentServer, DPeer) {
    let prefs = Arc::new(Prefs::load(&path.join("system.json")).unwrap());
    prefs.set("client_id", id).unwrap();
    let (signing_key, public_key) = plain_libs::crypto::ed25519_generate();
    prefs
        .set("signature_private_key", base64_encode(&signing_key[..32]))
        .unwrap();
    let server = ContentServer::start(path, &base64_encode(&[seed; 32]), prefs).unwrap();
    let mut peer = DPeer::new(id, "USB fixture", "", None, DeviceType::Phone);
    peer.status = PeerStatus::Paired;
    peer.key = base64_encode(&[7; 32]);
    peer.public_key = base64_encode(&public_key);
    peer.encryption_public_key = Some(plain_libs::crypto::hpke::public_key(&[seed; 32]));
    (server, peer)
}

async fn start(server: &ContentServer) {
    let (cert, secret) = plain_libs::tls::generate_pem(&["localhost".into()]).unwrap();
    server.start_public(0, 0, cert, secret).await.unwrap();
}

#[tokio::test]
async fn paired_chat_is_bidirectional_without_ip_and_marks_only_authenticated_routes() {
    let _mdns = TEST_LOCK.lock().await;
    let desktop_dir = plain_libs::temporary::tempdir().unwrap();
    let phone_dir = plain_libs::temporary::tempdir().unwrap();
    let (desktop, desktop_peer) = fixture(
        desktop_dir.path(),
        "706c6169-12ab-8345-9cde-0123456789ab",
        4,
    );
    let (phone, phone_peer) = fixture(phone_dir.path(), "706c6169-34cd-8678-9abc-0123456789cd", 5);
    let (desktop_runtime, phone_runtime) = (desktop.runtime(), phone.runtime());
    peers::save(&desktop_runtime.db, &[phone_peer.clone()], SaveMode::Insert).unwrap();
    peers::save(&phone_runtime.db, &[desktop_peer.clone()], SaveMode::Insert).unwrap();
    start(&desktop).await;
    start(&phone).await;

    let (host, accessory) = duplex(256);
    let phone_link = phone.usb_accessory();
    let phone_server = tokio::spawn(async move {
        let (read, write) = split(accessory);
        phone_link.serve(read, write).await
    });
    let (stop, cancellation) = watch::channel(false);
    let desktop_link = desktop.connect_usb_host(host, cancellation).await.unwrap();
    let mut closed = desktop_link.closed();
    assert_eq!(desktop_link.client_id(), phone_peer.id);
    desktop_link.probe_remote_access().await.unwrap();
    assert!(
        desktop_runtime
            .usb_routes
            .candidate(&phone_peer, false)
            .is_none()
    );
    assert!(
        phone_runtime
            .usb_routes
            .candidate(&desktop_peer, false)
            .is_none()
    );

    let content =
        r#"{"type":"MESSAGE","value":{"text":"USB fixture","format":"PLAIN","items":[]}}"#;
    let outgoing_id = record_id::generate();
    let incoming_id = record_id::generate();
    let outgoing = chat_item_request(&outgoing_id, content).unwrap();
    let incoming = chat_item_request(&incoming_id, content).unwrap();
    let key = [7; 32];
    let (sent, received) = timeout(Duration::from_secs(4), async {
        tokio::join!(
            peer_transport::send(desktop_runtime, &phone_peer, "", &key, &outgoing),
            peer_transport::send(phone_runtime, &desktop_peer, "", &key, &incoming),
        )
    })
    .await
    .unwrap();
    assert_eq!(sent.unwrap()["data"]["createChatItem"]["id"], outgoing_id);
    assert_eq!(
        received.unwrap()["data"]["createChatItem"]["id"],
        incoming_id
    );
    assert!(
        desktop_runtime
            .usb_routes
            .candidate(&phone_peer, false)
            .is_some()
    );
    assert!(
        phone_runtime
            .usb_routes
            .candidate(&desktop_peer, false)
            .is_some()
    );

    stop.send(true).unwrap();
    let _ = timeout(Duration::from_secs(2), closed.wait_for(|closed| *closed))
        .await
        .unwrap();
    phone_server.await.unwrap().unwrap();
    assert!(
        desktop_runtime
            .usb_routes
            .candidate(&phone_peer, true)
            .is_none()
    );
    assert!(
        phone_runtime
            .usb_routes
            .candidate(&desktop_peer, true)
            .is_none()
    );
    desktop.stop_core().await;
    phone.stop_core().await;
}
