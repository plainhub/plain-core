use crate::host::Host;
use plain_libs::serde_json::{Value, json};
use plain_rs::infrastructure::host::request_scope::NativeRequestScope;
use plain_server::native::graphql::NativeGraphqlExecutor;
use plain_server::server::ContentServer;
use std::sync::Arc;
use std::time::Duration;

struct Node {
    core: Arc<ContentServer>,
    host: tokio::task::JoinHandle<Result<(), String>>,
    native: NativeGraphqlExecutor,
    pairing_completions: plain_server::graphql::subscriptions::session::SubscriptionSession,
    scope: NativeRequestScope,
    port: u16,
    _directory: plain_libs::temporary::TempDir,
}

impl Node {
    async fn start() -> Self {
        let directory = plain_libs::temporary::tempdir().unwrap();
        let data = directory.path().join("data");
        std::fs::create_dir(&data).unwrap();
        std::fs::write(
            data.join("prefs.json"),
            json!({
                "device_name":"Acceptance fixture", "remote_access":true,
            })
            .to_string(),
        )
        .unwrap();
        let core = Arc::new(
            ContentServer::open_with_cache(&data, &directory.path().join("cache")).unwrap(),
        );
        let (certificate_pem, certificate_key) =
            plain_libs::tls::generate_pem(&["localhost".into()]).unwrap();
        let (_, port) = core
            .start_public(0, 0, certificate_pem, certificate_key)
            .await
            .unwrap();
        let host = tokio::spawn(Arc::new(Host::new(core.clone(), Vec::new)).run());
        let native = core.native_graphql().unwrap();
        let scope = NativeRequestScope::default();
        let subscription_id = native.open_subscriptions(scope.clone()).unwrap();
        let pairing_completions = native.subscription_session(subscription_id).unwrap();
        pairing_completions.send(r#"{"type":"subscribe","id":"pairing","payload":{"query":"subscription { pairingCompleted { deviceId } }"}}"#).unwrap();
        let ready: Value =
            plain_libs::serde_json::from_str(&pairing_completions.read().await.unwrap()).unwrap();
        assert_eq!(ready["payload"]["extensions"]["subscriptionReady"], true);
        Self {
            core,
            host,
            native,
            pairing_completions,
            scope,
            port,
            _directory: directory,
        }
    }

    async fn close(mut self) {
        self.core.close_native_scope(&self.scope).await.unwrap();
        self.core.stop_core().await;
        (&mut self.host).await.unwrap().unwrap();
    }

    async fn paired(&mut self, peer_id: &str) {
        tokio::time::timeout(Duration::from_secs(15), async {
            for _ in 0..128 {
                let frame: Value = plain_libs::serde_json::from_str(
                    &self.pairing_completions.read().await.unwrap(),
                )
                .unwrap();
                if frame["payload"]["data"]["pairingCompleted"]["deviceId"] == peer_id {
                    return;
                }
            }
            panic!("pairing did not complete");
        })
        .await
        .unwrap();
    }
}

impl Drop for Node {
    fn drop(&mut self) {
        self.scope.close();
        self.host.abort();
    }
}

async fn query(native: &NativeGraphqlExecutor, document: &str, variables: Value) -> Value {
    let response = native
        .execute(
            plain_graphql::Request::new(document)
                .variables(plain_graphql::Variables::from_json(variables)),
        )
        .await;
    assert!(response.errors.is_empty(), "{:?}", response.errors);
    response.data.into_json().unwrap()
}

#[tokio::test]
async fn native_password_and_approval_pairing_enables_actual_chat_and_preserves_the_third_node() {
    let mut first = Node::start().await;
    let second = Node::start().await;
    let third = Node::start().await;
    query(
        &second.native,
        r#"mutation{
        passwordType:setPref(key:"password_type",value:"FIXED")
        password:setPref(key:"password",value:"fixture-password")
        twoFactor:setPref(key:"login_require_approval",value:true)
    }"#,
        json!({}),
    )
    .await;
    let second_id = second.native.client_id();
    let remote_state = second.core.runtime();
    first
        .core
        .runtime()
        .nearby_devices
        .observe(plain_rs::features::discovery::nearby_devices::Device {
            id: second_id.into(),
            name: "Fixture".into(),
            ips: vec!["127.0.0.1".into()],
            port: second.port,
            remote_access: true,
            signature_public_key: plain_libs::utils::base64::base64_encode(
                &plain_rs::features::prefs::security::signing_keypair(
                    &remote_state.prefs,
                )
                .unwrap()[32..],
            ),
            device_type: plain_rs::features::chat::enums::DeviceType::Computer,
            version: "1".into(),
            platform: "fixture".into(),
            last_seen_at: plain_rs::infrastructure::db::now_iso(),
            discovery_methods: vec![
                plain_rs::features::discovery::nearby_devices::DiscoveryMethod::Lan,
            ],
        })
        .unwrap();
    let started = query(
        &first.native,
        r#"mutation($peerId:ID!){pairPeer(peerId:$peerId,input:{ mode:MANAGE,password:"fixture-password"})}"#,
        json!({"peerId":second_id}),
    )
    .await;
    let request_id = tokio::time::timeout(Duration::from_secs(15), async {
        loop {
            let pending = second
                .core
                .native_management()
                .unwrap()
                .web_login_requests(None)
                .unwrap();
            if let Some(request) = pending.requests.first() {
                break request.request_id.clone();
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap();
    second
        .core
        .native_management()
        .unwrap()
        .confirm_web_login(request_id, true)
        .await
        .unwrap();
    assert_eq!(started["pairPeer"], true);
    first.paired(second_id).await;
    let peers = "{peers{id status key token publicKey}}";
    let first_peers = query(&first.native, peers, json!({})).await;
    let second_peers = query(&second.native, peers, json!({})).await;
    assert_eq!(first_peers["peers"].as_array().unwrap().len(), 1);
    assert_eq!(second_peers["peers"].as_array().unwrap().len(), 1);
    let first_id = first.native.client_id();
    let second_id = second.native.client_id();
    assert_eq!(first_peers["peers"][0]["id"], second_id);
    assert_eq!(second_peers["peers"][0]["id"], first_id);
    assert_eq!(first_peers["peers"][0]["status"], "PAIRED");
    assert_eq!(second_peers["peers"][0]["status"], "PAIRED");
    assert_eq!(
        first_peers["peers"][0]["key"],
        second_peers["peers"][0]["key"]
    );
    assert_eq!(
        plain_libs::utils::base64::base64_decode(
            first_peers["peers"][0]["token"].as_str().unwrap()
        )
        .len(),
        32
    );
    let controller_before = first.core.runtime().cast.snapshot().version;
    let remote_scope = NativeRequestScope::default();
    let remote_handle = first
        .native
        .open_peer_subscriptions(
            plain_rs::infrastructure::protocols::graphql::PeerSubscriptionTarget {
                peer_id: second_id.into(),
                public_key: first_peers["peers"][0]["publicKey"]
                    .as_str()
                    .unwrap()
                    .into(),
            },
            remote_scope.clone(),
        )
        .unwrap();
    let remote = first.native.subscription_session(remote_handle).unwrap();
    remote.send(r#"{"type":"subscribe","id":"cast","payload":{"query":"subscription { dlnaSenderChanged { version items { path } } }"}}"#).unwrap();
    async fn cast_snapshot(
        session: &plain_server::graphql::subscriptions::session::SubscriptionSession,
    ) -> Value {
        tokio::time::timeout(Duration::from_secs(10), async {
            loop {
                let value: Value =
                    plain_libs::serde_json::from_str(&session.read().await.unwrap()).unwrap();
                assert_eq!(value["type"], "next", "{value}");
                if value["payload"]["extensions"]["subscriptionReady"] == true {
                    continue;
                }
                return value["payload"]["data"]["dlnaSenderChanged"].clone();
            }
        })
        .await
        .unwrap()
    }
    let initial = cast_snapshot(&remote).await;
    assert_eq!(initial["items"], json!([]));
    query(
        &second.native,
        r#"mutation { addDlnaItem(item:{path:"/target/owned.mp3",title:"Owned",type:AUDIO}) { version } }"#,
        json!({}),
    )
    .await;
    let updated = cast_snapshot(&remote).await;
    assert_eq!(updated["items"], json!([{"path":"/target/owned.mp3"}]));
    assert!(updated["version"].as_u64().unwrap() > initial["version"].as_u64().unwrap());
    assert_eq!(
        first.core.runtime().cast.snapshot().version,
        controller_before
    );
    remote_scope.close();
    assert!(
        tokio::time::timeout(Duration::from_secs(2), remote.read())
            .await
            .unwrap()
            .is_err()
    );
    first.native.close_subscriptions(remote_handle);
    let png = plain_libs::utils::base64::base64_decode(
        "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAIAAACQd1PeAAAADElEQVR4nGNgcGgAAAEEAMGam+LMAAAAAElFTkSuQmCC",
    );
    let first_runtime = first.core.runtime();
    let second_runtime = second.core.runtime();
    let sender_files = plain_rs::features::files::app_files::FileStore::new(
        first_runtime.db.clone(),
        first_runtime.directory.clone(),
    );
    let mut items = Vec::new();
    let files = [
        ("IMAGE", "fixture.png", "image/png", png.as_slice()),
        (
            "FILE",
            "fixture.txt",
            "text/plain",
            b"Mixed fixture file".as_slice(),
        ),
    ];
    for (kind, name, mime, bytes) in files {
        let source = first._directory.path().join(name);
        std::fs::write(&source, bytes).unwrap();
        let file = sender_files
            .import(source, name.into(), mime.into(), false)
            .await
            .unwrap();
        let suffix = file.real_path.rsplit('/').next().unwrap();
        items.push(json!({"type":kind,"attachment":{
            "id":name,"uri":format!("fid:{suffix}"),"fileName":name,"size":bytes.len()
        }}));
    }
    let content = json!({"message":{"text":"**Mixed message**","format":"MARKDOWN","items":items}});
    let sent = query(&first.native, "mutation($targets:[String!]!,$content:ChatContentInput!){sendChatItems(id:\"01933aa4-5400-7a00-8000-000000000001\",targets:$targets,content:$content){id status}}",
        json!({"targets":[format!("peer:{second_id}")],"content":content})).await;
    assert_eq!(sent["sendChatItems"][0]["status"], "SENT");
    let received = query(&second.native, "query($query:String!){chatItems(query:$query,offset:0,limit:10,sortBy:NEWEST_FIRST){id fromId toId content{... on ChatMessageContent{__typename text format items{type attachment{id uri}}}}}}",
        json!({"query":format!("peer:{first_id}")})).await;
    let message = &received["chatItems"][0];
    assert_eq!(message["fromId"], first_id);
    assert_eq!(message["toId"], "me");
    assert_eq!(message["content"]["__typename"], "ChatMessageContent");
    assert_eq!(message["content"]["text"], "**Mixed message**");
    assert_eq!(message["content"]["format"], "MARKDOWN");
    let items = message["content"]["items"].as_array().unwrap();
    assert_eq!(items.len(), 2);
    for (item, (kind, name, _, _)) in items.iter().zip(files) {
        assert_eq!(item["type"], kind);
        assert_eq!(item["attachment"]["id"], name);
    }
    let message_id = message["id"].as_str().unwrap();
    let imported = tokio::time::timeout(Duration::from_secs(15), async {
        loop {
            let row = second_runtime.db.get_chat_by_id(message_id).unwrap();
            let content: Value = plain_libs::serde_json::from_str(&row.content).unwrap();
            let imported = content["value"]["items"]
                .as_array()
                .unwrap()
                .iter()
                .map(|item| {
                    item["attachment"]["uri"]
                        .as_str()
                        .unwrap()
                        .strip_prefix("fid:")
                        .map(ToOwned::to_owned)
                })
                .collect::<Option<Vec<_>>>();
            if let Some(imported) = imported {
                break imported;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .expect("both attachments must download from the paired sender");
    for (suffix, (_, _, _, bytes)) in imported.iter().zip(files) {
        let hash = suffix.split('.').next().unwrap();
        let row = second_runtime.db.app_file_get(hash).unwrap().unwrap();
        assert_eq!(
            std::fs::read(second_runtime.directory.join(row.real_path)).unwrap(),
            bytes
        );
    }
    assert_eq!(
        query(
            &third.native,
            "{peers{id} chatConversations{id}}",
            json!({})
        )
        .await,
        json!({"peers":[],"chatConversations":[]})
    );
    first.close().await;
    second.close().await;
    third.close().await;
}
