use super::*;
use crate::features::chat::enums::DeviceType;
use crate::infrastructure::db::chat_store::SaveMode;
use plain_libs::protocols::http_client;
use plain_libs::serde_json::json;

#[test]
fn reconnect_backoff_has_the_existing_one_to_thirty_second_bounds() {
    let mut delay = Duration::from_secs(1);
    for seconds in [2, 4, 8, 16, 30, 30] {
        delay = next_delay(delay);
        assert_eq!(delay, Duration::from_secs(seconds));
    }
}

fn peer() -> DPeer {
    let mut peer = DPeer::new("peer", "Fixture", "::1", Some(18443), DeviceType::Computer);
    peer.token = plain_libs::utils::base64::base64_encode(&[7; 32]);
    peer
}

async fn fixture() -> (
    plain_libs::temporary::TempDir,
    crate::test_runtime::Core,
    CoreRuntime,
) {
    let directory = plain_libs::temporary::tempdir().unwrap();
    let core = crate::test_runtime::Core::open_with_cache(
        &directory.path().join("data"),
        &directory.path().join("cache"),
    )
    .unwrap();
    let state = core.runtime_state();
    state.management.shutdown().await;
    (directory, core, state)
}

#[test]
fn connection_identity_uses_the_canonical_tls_address_and_encodes_the_local_client_id() {
    let peer = peer();
    let actor = "actor&auth=1 /?";
    let result = identity(&peer, actor, "https://[::1]:18443").unwrap();
    let url = http_client::Url::parse(&result.url).unwrap();
    assert_eq!(url.scheme(), "wss");
    assert_eq!(url.host_str(), Some("[::1]"));
    assert_eq!(url.port(), Some(18443));
    assert_eq!(url.path(), "/");
    assert_eq!(
        url.query_pairs().collect::<Vec<_>>(),
        vec![("cid".into(), actor.into())]
    );
    assert!(!result.url.contains(&peer.token));
    let mut renamed = peer.clone();
    renamed.name = "Renamed".into();
    assert!(identity(&renamed, actor, "https://[::1]:18443").unwrap() == result);
}

#[test]
fn chat_only_self_invalid_token_and_missing_address_records_do_not_open_management_sessions() {
    let mut peer = peer();
    assert!(identity(&peer, "peer", "https://[::1]:18443").is_none());
    assert!(identity(&peer, "", "https://[::1]:18443").is_none());
    assert!(identity(&peer, "706c6169-5847-8f52-9073-afe9de5f9211", "").is_none());
    assert!(identity(&peer, "706c6169-5847-8f52-9073-afe9de5f9211", "http://[::1]:8080").is_none());
    peer.port = None;
    assert!(identity(&peer, "706c6169-5847-8f52-9073-afe9de5f9211", "https://[::1]:18443").is_none());
    peer.port = Some(18443);
    for token in [
        String::new(),
        "invalid".into(),
        plain_libs::utils::base64::base64_encode(&[7; 31]),
    ] {
        peer.token = token;
        assert!(identity(&peer, "706c6169-5847-8f52-9073-afe9de5f9211", "https://[::1]:18443").is_none());
    }
}

#[tokio::test]
async fn reconciliation_reuses_unchanged_workers_and_retires_replaced_and_removed_workers() {
    let (_directory, core, state) = fixture().await;
    let identity = identity(&peer(), "706c6169-5847-8f52-9073-afe9de5f9211", "https://[::1]:18443").unwrap();
    let (cancel, canceled) = watch::channel(false);
    let job = tokio::spawn(std::future::pending::<()>());
    let id = job.id();
    let mut workers = HashMap::from([(
        "peer".into(),
        Worker {
            identity: identity.clone(),
            cancel,
            job,
        },
    )]);
    reconcile(
        &state,
        &mut workers,
        HashMap::from([("peer".into(), identity.clone())]),
    )
    .await;
    assert_eq!(workers["peer"].job.id(), id);
    assert!(!*canceled.borrow());
    core.stop_core().await;
    let mut replacement = identity;
    replacement.token = plain_libs::utils::base64::base64_encode(&[8; 32]);
    reconcile(
        &state,
        &mut workers,
        HashMap::from([("peer".into(), replacement)]),
    )
    .await;
    assert_ne!(workers["peer"].job.id(), id);
    assert!(*canceled.borrow());
    let removed = workers["peer"].cancel.subscribe();
    reconcile(&state, &mut workers, HashMap::new()).await;
    assert!(workers.is_empty());
    assert!(*removed.borrow());
}

#[tokio::test]
async fn relay_rechecks_credentials_and_addresses_under_the_database_lock() {
    let (_directory, core, state) = fixture().await;
    let mut peer = peer();
    peer.port = None;
    peers::save(&state.db, &[peer.clone()], SaveMode::Insert).unwrap();
    let expected = Identity {
        url: "wss://[::1]/?cid=706c6169-5847-8f52-9073-afe9de5f9211".into(),
        token: peer.token.clone(),
        ip: peer.ip.clone(),
        port: None,
    };
    let (generation, mut requests) = state.host.connect();
    assert!(
        publish_clipboard_change(&state, "peer", &expected, &watch::channel(false).1)
            .await
            .unwrap()
    );
    let relayed = requests.try_recv().unwrap();
    assert_eq!(relayed["method"], "peerClipboardChanged");
    assert_eq!(
        relayed["params"],
        json!({"peerIds":["peer"],"refreshAll":false})
    );
    state
        .host
        .reply(generation, json!({"id":relayed["id"],"result":null}))
        .unwrap();
    state.db.with_conn(|connection| {
        connection
            .execute("UPDATE peers SET manage_token=NULL WHERE id='peer'", [])
            .unwrap()
    });
    assert!(
        !publish_clipboard_change(&state, "peer", &expected, &watch::channel(false).1)
            .await
            .unwrap()
    );
    state.db.with_conn(|connection| {
        connection
            .execute(
                "UPDATE peers SET manage_token=?1,ip='127.0.0.1' WHERE id='peer'",
                [plain_libs::utils::base64::base64_decode(&peer.token)],
            )
            .unwrap()
    });
    assert!(
        !publish_clipboard_change(&state, "peer", &expected, &watch::channel(false).1)
            .await
            .unwrap()
    );
    assert!(requests.try_recv().is_err());
    state.host.disconnect(generation);
    core.stop_core().await;
}

#[tokio::test]
async fn a_stopped_core_cannot_relay_an_event_even_when_credentials_still_match() {
    let (_directory, core, state) = fixture().await;
    let mut peer = peer();
    peer.port = None;
    peers::save(&state.db, &[peer.clone()], SaveMode::Insert).unwrap();
    let expected = Identity {
        url: "wss://[::1]/".into(),
        token: peer.token,
        ip: peer.ip,
        port: None,
    };
    core.stop_core().await;
    assert!(
        !publish_clipboard_change(&state, "peer", &expected, &watch::channel(false).1)
            .await
            .unwrap()
    );
}

#[tokio::test]
async fn peer_snapshot_waits_for_the_database_without_blocking_the_async_thread() {
    let (_directory, core, state) = fixture().await;
    let (locked, ready) = tokio::sync::oneshot::channel();
    let (release, released) = std::sync::mpsc::channel();
    let db = state.db.clone();
    let holder = std::thread::spawn(move || {
        // Hold the same connection that the peer snapshot reads from.
        db.with_reader(|_| {
            locked.send(()).unwrap();
            released.recv_timeout(Duration::from_secs(10))
        })
    });
    ready.await.unwrap();
    let mut pending = Box::pin(desired(&state, "706c6169-5847-8f52-9073-afe9de5f9211"));
    let yielded = std::future::poll_fn(|context| {
        std::task::Poll::Ready(std::future::Future::poll(pending.as_mut(), context).is_pending())
    })
    .await;
    release
        .send(())
        .expect("snapshot did not yield while the reader was held");
    holder.join().unwrap().unwrap();
    assert!(yielded, "snapshot completed while the reader was held");
    assert!(pending.await.unwrap().1.is_empty());
    core.stop_core().await;
}

#[tokio::test]
async fn a_canceled_worker_cannot_publish_even_while_credentials_still_match() {
    let (_directory, core, state) = fixture().await;
    let peer = peer();
    peers::save(&state.db, &[peer.clone()], SaveMode::Insert).unwrap();
    let expected = identity(&peer, "706c6169-5847-8f52-9073-afe9de5f9211", "https://[::1]:18443").unwrap();
    let (generation, mut requests) = state.host.connect();
    let (_cancel, canceled) = watch::channel(true);
    assert!(
        !publish_clipboard_change(&state, "peer", &expected, &canceled)
            .await
            .unwrap()
    );
    assert!(requests.try_recv().is_err());
    state.host.disconnect(generation);
    core.stop_core().await;
}

#[tokio::test]
async fn management_data_requests_only_follow_subscription_signals() {
    let (_directory, core, state) = fixture().await;
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let mut peer = peer();
    peer.ip = address.ip().to_string();
    peer.port = Some(address.port());
    peers::save(&state.db, std::slice::from_ref(&peer), SaveMode::Insert).unwrap();
    let identity = identity(&peer, "manager", &format!("https://{address}")).unwrap();
    let changed = tokio::sync::Notify::new();
    let (cancel, canceled) = watch::channel(false);
    {
        let worker = follow_data(&state, &peer.id, &identity, &canceled, &changed);
        tokio::pin!(worker);
        for _ in 0..2 {
            tokio::time::pause();
            tokio::select! {
                _ = &mut worker => panic!("worker exited"),
                _ = listener.accept() => panic!("unexpected request without a subscription signal"),
                _ = tokio::time::sleep(Duration::from_secs(181)) => {}
            }
            tokio::time::resume();
            changed.notify_one();
            tokio::select! {
                _ = &mut worker => panic!("worker exited"),
                result = tokio::time::timeout(Duration::from_secs(5), listener.accept()) => {
                    drop(result.unwrap().unwrap());
                }
            }
        }
        cancel.send_replace(true);
        changed.notify_one();
        tokio::time::pause();
        tokio::select! {
            _ = &mut worker => panic!("worker exited"),
            _ = listener.accept() => panic!("canceled peer was queried"),
            _ = tokio::time::sleep(Duration::from_secs(181)) => {}
        }
        tokio::time::resume();
    }
    core.stop_core().await;
}

#[tokio::test]
async fn failed_management_connection_finishes_loading_without_a_snapshot() {
    let (_directory, core, state) = fixture().await;
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let mut peer = peer();
    peer.ip = address.ip().to_string();
    peer.port = Some(address.port());
    let identity = identity(&peer, "manager", &format!("https://{address}")).unwrap();
    let store = &state.management.notifications;
    store.reconcile(
        std::slice::from_ref(&peer),
        &HashMap::from([(peer.id.clone(), identity.clone())]),
        &state.host,
    );
    assert_eq!(store.snapshot()["groups"][0]["loading"], true);
    let (_cancel, canceled) = watch::channel(false);
    tokio::select! {
        _ = run(state.clone(), peer.id, identity, canceled) => panic!("worker exited"),
        _ = async {
            for _ in 0..2 {
                drop(tokio::time::timeout(Duration::from_secs(5), listener.accept()).await.unwrap().unwrap());
            }
        } => {}
    }
    let group = &store.snapshot()["groups"][0];
    assert_eq!(group["loading"], false);
    assert_eq!(group["online"], false);
    core.stop_core().await;
}
