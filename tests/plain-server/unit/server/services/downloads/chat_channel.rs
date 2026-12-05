use super::{enqueue, fixture, terminal};
use plain_libs::{
    serde_json::json,
    utils::base64::{base64_decode, base64_encode},
};
use plain_rs::features::{
    chat::{
        attachments::app_file_store,
        channels::messages::ChannelMember,
        enums::{DeviceType, PeerStatus},
    },
    files::resource_link,
    prefs::security,
};
use plain_rs::infrastructure::{
    db::{
        DChannel, DChat, DPeer,
        chat_store::{SaveMode, channels, messages, peers},
    },
    protocols::ble::HttpRequest,
};

#[tokio::test]
async fn channel_attachment_uses_membership_and_signed_request_without_a_pairing_token() {
    let (dir, client_server, client) = fixture();
    let (remote_dir, source_server, _) = fixture();
    let source = source_server.runtime_state();
    source.prefs.set("client_id", "peer").unwrap();
    let actor = client.native_client_id().unwrap();
    let mut channel = DChannel::new("Chat", "peer");
    channel.members = plain_libs::serde_json::to_string(&[
        ChannelMember::new(&actor),
        ChannelMember::new("peer"),
    ])
    .unwrap();
    for (local, remote, id) in [
        (&client, &source.core, "peer"),
        (&source.core, &client, actor.as_str()),
    ] {
        let mut peer = DPeer::new(id, "Member", "", None, DeviceType::Phone);
        peer.status = PeerStatus::Channel;
        peer.public_key = security::snapshot(&remote.prefs)
            .unwrap()
            .signature_public_key;
        peer.encryption_public_key = Some(security::encryption_public_key(&remote.prefs).unwrap());
        peers::save(&local.db, &[peer], SaveMode::Upsert).unwrap();
        channels::save(&local.db, &[channel.clone()], SaveMode::Insert).unwrap();
    }
    let payload = b"channel attachment";
    let file = app_file_store::import_bytes(
        &source.db,
        remote_dir.path(),
        payload,
        "application/octet-stream",
    )
    .unwrap();
    let id = resource_link::seal(
        &resource_link::Scope::Session("peer".into()),
        &base64_decode(&source.native_url_token().unwrap()),
        &resource_link::Resource::reference(&format!("fid:{}", file.fid_suffix)),
    )
    .unwrap();
    let row = DChat::new("peer", &actor, &channel.id, &json!({"type":"MESSAGE","value":{"format":"PLAIN","items":[
        {"type":"FILE","attachment":{"id":"file","uri":format!("fsid:{id}"),"fileName":"channel.bin","size":payload.len()}}
    ]}}).to_string());
    client.db.insert_chat(&row).unwrap();
    let (generation, mut requests) = crate::test_support::HostRequests::connect(&client.host);
    let host = client.host.clone();
    let responder = tokio::spawn(async move {
        while let Some(call) = requests.recv().await {
            let result = match call["method"].as_str().unwrap() {
                "peerTransportCapabilities" => json!(["BLE"]),
                "bleHttpExchange" => {
                    let wire = base64_decode(call["params"]["request"].as_str().unwrap());
                    let mut request = HttpRequest::decode(&wire).unwrap();
                    assert_eq!(request.header_value("c-cid"), Some(channel.id.as_bytes()));
                    assert_eq!(request.header_value("c-id"), Some(actor.as_bytes()));
                    assert_eq!(request.method, "GET");
                    let body = std::mem::take(&mut request.body);
                    assert!(body.len() > 32);
                    assert!(
                        crate::http::ble::dispatch(source.clone(), &request.encode().unwrap())
                            .await
                            .is_err()
                    );
                    request.body = body;
                    request.method = "HEAD".into();
                    assert!(
                        crate::http::ble::dispatch(source.clone(), &request.encode().unwrap())
                            .await
                            .is_err()
                    );
                    let response = crate::http::ble::dispatch(source.clone(), &wire)
                        .await
                        .unwrap();
                    assert!(
                        crate::http::ble::dispatch(source.clone(), &wire)
                            .await
                            .is_err()
                    );
                    json!({"response":base64_encode(&response)})
                }
                "peerTransportSocketCloseAll" => json!(true),
                other => panic!("{other}"),
            };
            host.reply(generation, json!({"id":call["id"],"result":result}))
                .unwrap();
        }
    });
    assert_download(&client_server, &client, dir.path(), &row.id, payload).await;
    client.host.disconnect(generation);
    responder.abort();
    let (cert, key) = plain_libs::tls::generate_pem(&["localhost".into()]).unwrap();
    let (_, port) = source_server.start_public(0, 0, cert, key).await.unwrap();
    let mut peer = peers::get(&client.db, "peer").unwrap().unwrap();
    peer.ip = "127.0.0.1".into();
    peer.port = Some(port);
    peers::save(&client.db, &[peer], SaveMode::Update).unwrap();
    let lan_message = DChat::new(
        &row.from_id,
        &row.to_id,
        row.channel_id.as_ref().unwrap(),
        &row.content,
    );
    client.db.insert_chat(&lan_message).unwrap();
    assert_download(
        &client_server,
        &client,
        dir.path(),
        &lan_message.id,
        payload,
    )
    .await;

    client_server.shutdown().await;
    source_server.shutdown().await;
}

async fn assert_download(
    server: &crate::server::ContentServer,
    client: &plain_rs::runtime::Runtime,
    directory: &std::path::Path,
    message_id: &str,
    payload: &[u8],
) {
    enqueue(server, message_id, &["file"]).await;
    let failure = terminal(client, message_id).await;
    assert!(failure.is_none(), "{failure:?}");
    let stored = messages::get(&client.db, message_id).unwrap().unwrap();
    let content: plain_libs::serde_json::Value =
        plain_libs::serde_json::from_str(&stored.content).unwrap();
    let hash = content["value"]["items"][0]["attachment"]["uri"]
        .as_str()
        .unwrap()
        .strip_prefix("fid:")
        .unwrap()
        .split('.')
        .next()
        .unwrap();
    let file = client.db.app_file_get(hash).unwrap().unwrap();
    assert_eq!(
        std::fs::read(directory.join(file.real_path)).unwrap(),
        payload
    );
}
