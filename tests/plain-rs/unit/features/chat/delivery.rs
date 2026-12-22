use super::*;
use crate::features::chat::enums::ChatStatus;
use crate::features::chat::enums::DeviceType;
use crate::features::chat::enums::PeerStatus;
use crate::features::chat::messages::message_lifecycle;
use crate::infrastructure::db::DPeer;
use crate::infrastructure::db::chat_store::SaveMode;
use plain_libs::utils::base64::base64_encode;
use plain_libs::serde_json::{Value, json};
use std::sync::atomic::{AtomicUsize, Ordering};
struct Transport {
    calls: AtomicUsize,
    db: Db,
    change_content: bool,
    #[cfg(feature = "link-preview")]
    append_preview: bool,
    dispatches: std::sync::Mutex<Vec<(String, String)>>,
}
impl PeerTransport for Transport {
    async fn post<'a>(
        &'a self,
        _: &'a str,
        _: &'a str,
        _: Option<&'a str>,
        _: &'a [u8],
    ) -> std::result::Result<Vec<u8>, String> {
        unreachable!()
    }
    async fn message(
        &self,
        dispatch: &PeerDispatch<'_>,
        body: &str,
    ) -> std::result::Result<(), String> {
        let peer = dispatch.peer;
        let channel_id = dispatch.channel_id;
        self.calls.fetch_add(1, Ordering::SeqCst);
        assert_eq!(dispatch.key, if channel_id.is_empty() { &[7; 32] } else { &[41; 32] });
        let graphql: Value = plain_libs::serde_json::from_str(&body).unwrap();
        self.dispatches.lock().unwrap().push((
            graphql["variables"]["id"].as_str().expect("every delivery uses the saved message ID").into(),
            graphql["requestId"].as_str().unwrap().into(),
        ));
        let message = &graphql["variables"]["content"]["message"];
        assert_eq!(message["format"], "PLAIN");
        assert_eq!(message["items"], json!([]));
        #[cfg(feature = "link-preview")]
        if self.append_preview {
            let id = graphql["variables"]["id"].as_str().unwrap();
            crate::features::chat::link_preview::append(
                &self.db, id, "https://example.com",
                &json!({"url":"https://example.com", "title":"Fixture"}),
            ).unwrap().unwrap();
        }
        if self.change_content {
            self.db
                .with_conn(|c| {
                    c.execute(
                        "UPDATE chats SET content=?1 WHERE to_id=?2",
                        plain_libs::rusqlite::params![r#"{"type":"MESSAGE","value":{"format":"PLAIN","items":[],"text":"newer"}}"#, peer.id],
                    )
                })
                .unwrap();
        }
        if peer.id == "offline" {
            Err("offline".into())
        } else {
            assert!(channel_id.is_empty() || channel_id == "group");
            Ok(())
        }
    }
}
fn setup() -> (Db, Vec<u8>) {
    let db = Db::open(std::path::Path::new(":memory:")).unwrap();
    for id in ["peer", "offline", "unpaired"] {
        let mut peer = DPeer::new(id, id, "", None, DeviceType::Phone);
        peer.key = base64_encode(&[7; 32]);
        peer.encryption_public_key = Some([41; 32]);
        peer.status = if id == "unpaired" {
            PeerStatus::Unpaired
        } else {
            PeerStatus::Paired
        };
        peers::save(&db, &[peer], SaveMode::Insert).unwrap();
    }
    (db, plain_libs::crypto::ed25519_generate().0.to_vec())
}
const TEXT: &str = r#"{"type":"MESSAGE","value":{"format":"PLAIN","items":[],"text":"fixture"}}"#;

#[tokio::test]
async fn attachment_delivery_uses_runtime_credentials_without_a_session_row() {
    struct Attachments {
        key: Vec<u8>,
        reference: String,
        calls: AtomicUsize,
    }
    impl PeerTransport for Attachments {
        async fn post<'a>(&'a self, _: &'a str, _: &'a str, _: Option<&'a str>, _: &'a [u8]) -> std::result::Result<Vec<u8>, String> {
            unreachable!()
        }
        async fn message(&self, _: &PeerDispatch<'_>, body: &str) -> std::result::Result<(), String> {
            self.calls.fetch_add(1, Ordering::SeqCst);
            let wire: Value = plain_libs::serde_json::from_str(body).unwrap();
            let id = wire["variables"]["content"]["message"]["items"][0]["attachment"]["uri"]
                .as_str().unwrap().strip_prefix("fsid:").unwrap();
            let (scope, payload) = crate::features::files::resource_link::parse(id).unwrap();
            assert_eq!(scope, crate::features::files::resource_link::Scope::Session("706c6169-1ac2-825a-8c79-0951ec181d4a".into()));
            assert_eq!(crate::features::files::resource_link::open(&scope, &self.key, payload).unwrap(), crate::features::files::resource_link::Resource::reference(&self.reference));
            Ok(())
        }
    }
    let (db, signing_key) = setup();
    let directory = plain_libs::temporary::tempdir().unwrap();
    let file = crate::features::chat::attachments::app_file_store::import_bytes(&db, directory.path(), b"fixture", "text/plain").unwrap();
    let reference = format!("fid:{}", file.fid_suffix);
    let token = plain_libs::crypto::gen_token();
    let transport = Attachments { key: plain_libs::utils::base64::base64_decode(&token), reference: reference.clone(), calls: AtomicUsize::new(0) };
    let delivery = Delivery::new(db.clone(), Arc::from(token));
    let content = json!({"type":"MESSAGE","value":{"format":"PLAIN","items":[{"type":"FILE","attachment":{"id":"attachment","uri":reference,"fileName":"fixture.txt","size":7}}]}}).to_string();
    let chat = message_lifecycle::create(&db, "peer", "", &content).unwrap();
    let receipt = delivery.send(&transport, "706c6169-1ac2-825a-8c79-0951ec181d4a", &signing_key, &chat.id, None).await.unwrap();
    assert_eq!(receipt.chat.unwrap().status, ChatStatus::Sent);
    assert_eq!(transport.calls.load(Ordering::SeqCst), 1);
    assert!(db.session_list().unwrap().is_empty());
    assert_eq!(messages::get(&db, &chat.id).unwrap().unwrap().content, content);
}

#[tokio::test]
async fn routing_uses_current_db_and_retries_only_current_joined_members() {
    let (db, key) = setup();
    let transport = Transport {
        calls: AtomicUsize::new(0),
        db: db.clone(),
        change_content: false,
        #[cfg(feature = "link-preview")]
        append_preview: false,
        dispatches: Default::default(),
    };
    let delivery = Delivery::new(db.clone(), Arc::from(plain_libs::crypto::gen_token()));
    let local = message_lifecycle::create(&db, "local", "", TEXT).unwrap();
    assert_eq!(
        delivery
            .send(&transport, "706c6169-1ac2-825a-8c79-0951ec181d4a", &key, &local.id, None)
            .await
            .unwrap()
            .chat
            .unwrap()
            .status,
        ChatStatus::Sent
    );
    let unpaired = message_lifecycle::create(&db, "unpaired", "", TEXT).unwrap();
    assert_eq!(
        delivery
            .send(&transport, "706c6169-1ac2-825a-8c79-0951ec181d4a", &key, &unpaired.id, None)
            .await
            .unwrap()
            .chat
            .unwrap()
            .status,
        ChatStatus::Failed
    );
    assert_eq!(transport.calls.load(Ordering::SeqCst), 0);
    let peer = message_lifecycle::create(&db, "peer", "", TEXT).unwrap();
    assert_eq!(
        delivery
            .send(&transport, "706c6169-1ac2-825a-8c79-0951ec181d4a", &key, &peer.id, None)
            .await
            .unwrap()
            .chat
            .unwrap()
            .status,
        ChatStatus::Sent
    );
    let retried = delivery
        .send(&transport, "706c6169-1ac2-825a-8c79-0951ec181d4a", &key, &peer.id, None)
        .await.unwrap().chat.unwrap();
    assert_eq!(retried.status, ChatStatus::Sent);
    assert_eq!(retried.id, peer.id);
    let mut channel = crate::infrastructure::db::DChannel::new("group", "706c6169-1ac2-825a-8c79-0951ec181d4a");
    channel.id = "group".into();

    channel.members=json!([{"peerId":"706c6169-1ac2-825a-8c79-0951ec181d4a","status":"JOINED"},{"peerId":"peer","status":"JOINED"},{"peerId":"offline","status":"JOINED"},{"peerId":"pending","status":"PENDING"}]).to_string();
    channels::save(&db, &[channel.clone()], SaveMode::Insert).unwrap();
    let group = message_lifecycle::create(&db, "", "group", TEXT).unwrap();
    let partial = delivery
        .send(&transport, "706c6169-1ac2-825a-8c79-0951ec181d4a", &key, &group.id, None)
        .await
        .unwrap()
        .chat
        .unwrap();
    assert_eq!(partial.status, ChatStatus::Partial);
    let count = transport.calls.load(Ordering::SeqCst);
    assert!(
        delivery
            .send(
                &transport,
                "706c6169-1ac2-825a-8c79-0951ec181d4a",
                &key,
                &group.id,
                Some(vec!["pending".into()])
            )
            .await
            .is_err()
    );
    assert!(
        delivery
            .send(
                &transport,
                "706c6169-1ac2-825a-8c79-0951ec181d4a",
                &key,
                &group.id,
                Some(vec!["peer".into(), "peer".into()])
            )
            .await
            .is_err()
    );
    assert_eq!(transport.calls.load(Ordering::SeqCst), count);
    let retry = delivery
        .send(
            &transport,
            "706c6169-1ac2-825a-8c79-0951ec181d4a",
            &key,
            &group.id,
            Some(vec!["peer".into()]),
        )
        .await
        .unwrap()
        .chat
        .unwrap();
    assert_eq!(retry.status, ChatStatus::Partial);
    assert_eq!(
        plain_libs::serde_json::from_str::<Value>(retry.status_data.as_deref().unwrap()).unwrap()["results"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
    assert_eq!(transport.calls.load(Ordering::SeqCst), count + 1);
    let attempts = transport.dispatches.lock().unwrap();
    assert_eq!(attempts.iter().map(|(message, _)| message.as_str()).collect::<Vec<_>>(),
        vec![&peer.id, &peer.id, &group.id, &group.id, &group.id]);
    assert_ne!(attempts[0].1, attempts[1].1);
    assert_ne!(attempts[2].1, attempts[4].1);
    assert_ne!(attempts[3].1, attempts[4].1);
}
#[tokio::test]
async fn changed_content_cannot_be_marked_sent_by_an_older_attempt() {
    let (db, key) = setup();
    let delivery = Delivery::new(db.clone(), Arc::from(plain_libs::crypto::gen_token()));
    let transport = Transport {
        calls: AtomicUsize::new(0),
        db: db.clone(),
        change_content: true,
        #[cfg(feature = "link-preview")]
        append_preview: false,
        dispatches: Default::default(),
    };
    let chat = message_lifecycle::create(&db, "peer", "", TEXT).unwrap();
    assert!(
        delivery
            .send(&transport, "706c6169-1ac2-825a-8c79-0951ec181d4a", &key, &chat.id, None)
            .await
            .is_err()
    );
    let current = messages::get(&db, &chat.id).unwrap().unwrap();
    assert_eq!(current.status, ChatStatus::Pending);
    assert!(current.content.contains("newer"));
}
#[cfg(feature = "link-preview")]
#[tokio::test]
async fn link_preview_arriving_during_delivery_preserves_the_receipt() {
    let (db, key) = setup();
    let delivery = Delivery::new(db.clone(), Arc::from(plain_libs::crypto::gen_token()));
    let transport = Transport {
        calls: AtomicUsize::new(0),
        db: db.clone(),
        change_content: false,
        append_preview: true,
        dispatches: Default::default(),
    };
    for (peer, status) in [("peer", ChatStatus::Sent), ("offline", ChatStatus::Failed)] {
        let chat = message_lifecycle::create(&db, peer, "", &TEXT.replace("fixture", "https://example.com")).unwrap();
        let receipt = delivery.send(&transport, "706c6169-1ac2-825a-8c79-0951ec181d4a", &key, &chat.id, None).await.unwrap();
        assert_eq!(receipt.chat.unwrap().status, status);
        let current = messages::get(&db, &chat.id).unwrap().unwrap();
        assert_eq!(current.status, status);
        assert!(current.content.contains("Fixture"));
    }
}

#[test]
fn attachment_uris_and_response_receipts_match_mobile_contract() {
    let token = plain_libs::crypto::gen_token();
    for uri in [
        "fid:abc",
        "content://provider/123",
        "file:///tmp/a+b",
        "fsid:remote",
    ] {
        let content =
            json!({"type":"MESSAGE","value":{"format":"PLAIN","items":[{"type":"FILE","attachment":{"uri":uri,"name":"x"}}]}}).to_string();
        let wire = crate::features::chat::messages::content::peer_content(&content, "706c6169-2f9c-8c04-9f46-531986c5d258", &token)
            .unwrap();
        let wire: Value = plain_libs::serde_json::from_str(&wire).unwrap();
        let uri_wire = wire["value"]["items"][0]["attachment"]["uri"].as_str().unwrap();
        let (scope, payload) =
            crate::features::files::resource_link::parse(uri_wire.strip_prefix("fsid:").unwrap())
                .unwrap();
        assert_eq!(
            scope,
            crate::features::files::resource_link::Scope::Session("706c6169-2f9c-8c04-9f46-531986c5d258".into())
        );
        let resource = crate::features::files::resource_link::open(
            &scope,
            &plain_libs::utils::base64::base64_decode(&token),
            payload,
        )
        .unwrap();
        assert_eq!(
            resource,
            crate::features::files::resource_link::Resource::reference(uri)
        );
        assert!(
            crate::features::chat::messages::content::peer_content(
                &content,
                "706c6169-2f9c-8c04-9f46-531986c5d258",
                "invalid-token"
            )
            .is_err()
        );
    }
    assert!(
        crate::infrastructure::transport::contract::message_response(
            &json!({"data":{"createChatItem":{"id":"01933aa4-5400-7a00-8000-000000000013"}},"errors":[]})
        )
        .is_ok()
    );
    assert!(
        crate::infrastructure::transport::contract::message_response(
            &json!({"data":{"createChatItem":null}})
        )
        .is_err()
    );
    assert!(
        crate::infrastructure::transport::contract::message_response(
            &json!({"data":{"createChatItem":{"id":"01933aa4-5400-7a00-8000-000000000013"}},"errors":[{"message":"REJECTED"}]})
        )
        .is_err()
    );
}

#[tokio::test]
async fn concurrent_sends_serialize_and_reload_content_after_old_attempt_finishes() {
    struct Blocking {
        entered: tokio::sync::Notify,
        release: tokio::sync::Notify,
        calls: AtomicUsize,
    }
    impl PeerTransport for Blocking {
        async fn post<'a>(
            &'a self,
            _: &'a str,
            _: &'a str,
            _: Option<&'a str>,
            _: &'a [u8],
        ) -> std::result::Result<Vec<u8>, String> {
            unreachable!()
        }
        async fn message(
            &self,
            _: &PeerDispatch<'_>,
            body: &str,
        ) -> std::result::Result<(), String> {
            if self.calls.fetch_add(1, Ordering::SeqCst) == 0 {
                self.entered.notify_one();
                self.release.notified().await;
            } else {
                assert!(body.contains("newer"));
            }
            Ok(())
        }
    }
    let (db, key) = setup();
    let delivery = Arc::new(Delivery::new(db.clone(), Arc::from(plain_libs::crypto::gen_token())));
    let transport = Arc::new(Blocking {
        entered: tokio::sync::Notify::new(),
        release: tokio::sync::Notify::new(),
        calls: AtomicUsize::new(0),
    });
    let chat = message_lifecycle::create(&db, "peer", "", TEXT).unwrap();
    let one = {
        let d = delivery.clone();
        let t = transport.clone();
        let k = key.clone();
        let id = chat.id.clone();
        tokio::spawn(async move { d.send(&t, "706c6169-1ac2-825a-8c79-0951ec181d4a", &k, &id, None).await })
    };
    transport.entered.notified().await;
    messages::content(&db, &chat.id, r#"{"type":"MESSAGE","value":{"format":"PLAIN","items":[],"text":"newer"}}"#).unwrap();
    let two = {
        let d = delivery.clone();
        let t = transport.clone();
        let id = chat.id.clone();
        tokio::spawn(async move { d.send(&t, "706c6169-1ac2-825a-8c79-0951ec181d4a", &key, &id, None).await })
    };
    transport.release.notify_one();
    assert!(one.await.unwrap().is_err());
    let saved = two.await.unwrap().unwrap().chat.unwrap();
    assert_eq!(saved.status, ChatStatus::Sent);
    assert!(saved.content.contains("newer"));
    assert_eq!(transport.calls.load(Ordering::SeqCst), 2);
}

#[tokio::test]
async fn channel_delivers_to_online_members_while_first_member_waits() {
    struct Waiting {
        release: tokio::sync::Notify,
        received: Mutex<Vec<String>>,
    }
    impl PeerTransport for Waiting {
        async fn post<'a>(&'a self, _: &'a str, _: &'a str, _: Option<&'a str>, _: &'a [u8]) -> std::result::Result<Vec<u8>, String> {
            unreachable!()
        }
        async fn message(&self, dispatch: &PeerDispatch<'_>, _: &str) -> std::result::Result<(), String> {
            let peer = dispatch.peer;
            if peer.id == "offline" {
                self.release.notified().await;
                return Err("offline".into());
            }
            self.received.lock().unwrap().push(peer.id.clone());
            Ok(())
        }
    }
    let (db, key) = setup();
    let client = "706c6169-1ac2-825a-8c79-0951ec181d4a";
    let mut channel = crate::infrastructure::db::DChannel::new("group", "offline");
    channel.id = "concurrent-group".into();

    channel.members = json!([
        {"peerId":client,"status":"JOINED"},
        {"peerId":"offline","status":"JOINED"},
        {"peerId":"peer","status":"JOINED"},
        {"peerId":"unpaired","status":"JOINED"}
    ]).to_string();
    channels::save(&db, &[channel.clone()], SaveMode::Insert).unwrap();
    let row = message_lifecycle::create(&db, "", &channel.id, TEXT).unwrap();
    let delivery = Delivery::new(db.clone(), Arc::from(plain_libs::crypto::gen_token()));
    let transport = Waiting { release: tokio::sync::Notify::new(), received: Mutex::new(vec![]) };
    let mut sending = std::pin::pin!(delivery.send(&transport, client, &key, &row.id, None));
    std::future::poll_fn(|cx| {
        assert!(std::future::Future::poll(sending.as_mut(), cx).is_pending());
        std::task::Poll::Ready(())
    }).await;
    let mut received = transport.received.lock().unwrap().clone();
    received.sort();
    assert_eq!(received, ["peer", "unpaired"], "online recipients must not wait for the first offline device");
    let progress = messages::get(&db, &row.id).unwrap().unwrap();
    assert_eq!(progress.status, ChatStatus::Pending);
    let results: Value = plain_libs::serde_json::from_str(progress.status_data.as_deref().unwrap()).unwrap();
    assert_eq!(results["results"].as_array().unwrap().len(), 2);
    transport.release.notify_one();
    let done = sending.await.unwrap().chat.unwrap();
    assert_eq!(done.status, ChatStatus::Partial);
}

#[tokio::test]
async fn different_messages_to_the_same_device_keep_their_order() {
    struct Holding {
        calls: Mutex<Vec<String>>,
        release: tokio::sync::Notify,
    }
    impl PeerTransport for Holding {
        async fn post<'a>(&'a self, _: &'a str, _: &'a str, _: Option<&'a str>, _: &'a [u8]) -> std::result::Result<Vec<u8>, String> {
            unreachable!()
        }
        async fn message(&self, _: &PeerDispatch<'_>, body: &str) -> std::result::Result<(), String> {
            let wire: Value = plain_libs::serde_json::from_str(body).unwrap();
            let text = wire["variables"]["content"]["message"]["text"].as_str().unwrap();
            self.calls.lock().unwrap().push(text.into());
            if text == "first" { self.release.notified().await; }
            Ok(())
        }
    }
    let (db, key) = setup();
    let delivery = Delivery::new(db.clone(), Arc::from(plain_libs::crypto::gen_token()));
    let transport = Holding { calls: Mutex::new(vec![]), release: tokio::sync::Notify::new() };
    let first = message_lifecycle::create(&db, "peer", "", &TEXT.replace("fixture", "first")).unwrap();
    let second = message_lifecycle::create(&db, "peer", "", &TEXT.replace("fixture", "second")).unwrap();
    let mut a = std::pin::pin!(delivery.send(&transport, "me", &key, &first.id, None));
    let mut b = std::pin::pin!(delivery.send(&transport, "me", &key, &second.id, None));
    poll_fn(|cx| {
        assert!(a.as_mut().poll(cx).is_pending());
        assert!(b.as_mut().poll(cx).is_pending());
        Poll::Ready(())
    }).await;
    assert_eq!(*transport.calls.lock().unwrap(), ["first"]);
    transport.release.notify_one();
    assert_eq!(a.await.unwrap().chat.unwrap().status, ChatStatus::Sent);
    assert_eq!(b.await.unwrap().chat.unwrap().status, ChatStatus::Sent);
    assert_eq!(*transport.calls.lock().unwrap(), ["first", "second"]);
}
