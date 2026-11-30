use super::*;
use plain_libs::serde_json::json;

#[tokio::test(start_paused = true)]
async fn network_change_burst_restarts_once_and_accepts_the_next_burst() {
    use std::sync::atomic::AtomicUsize;
    let runtime = Runtime::default();
    let (_stop, stopped) = tokio::sync::watch::channel(false);
    let calls = Arc::new(AtomicUsize::new(0));
    let restart = || {
        let calls = calls.clone();
        async move {
            calls.fetch_add(1, Ordering::SeqCst);
        }
    };
    assert!(runtime.schedule_network_restart(stopped.clone(), restart()));
    tokio::task::yield_now().await;
    tokio::time::advance(std::time::Duration::from_millis(799)).await;
    assert_eq!(calls.load(Ordering::SeqCst), 0);
    assert!(!runtime.schedule_network_restart(stopped.clone(), restart()));
    tokio::time::advance(std::time::Duration::from_millis(1)).await;
    tokio::task::yield_now().await;
    assert_eq!(calls.load(Ordering::SeqCst), 1);
    assert!(runtime.schedule_network_restart(stopped, restart()));
    tokio::task::yield_now().await;
    tokio::time::advance(std::time::Duration::from_millis(800)).await;
    tokio::task::yield_now().await;
    assert_eq!(calls.load(Ordering::SeqCst), 2);
}

#[tokio::test(start_paused = true)]
async fn network_restart_cancels_on_runtime_stop_and_explicit_close() {
    use std::sync::atomic::AtomicUsize;
    for close in [false, true] {
        let runtime = Runtime::default();
        let (stop, stopped) = tokio::sync::watch::channel(false);
        let calls = Arc::new(AtomicUsize::new(0));
        let count = calls.clone();
        assert!(
            runtime.schedule_network_restart(stopped.clone(), async move {
                count.fetch_add(1, Ordering::SeqCst);
            })
        );
        tokio::task::yield_now().await;
        if close {
            runtime.cancel_network_restart();
        } else {
            stop.send_replace(true);
        }
        tokio::time::advance(std::time::Duration::from_secs(1)).await;
        tokio::task::yield_now().await;
        assert_eq!(calls.load(Ordering::SeqCst), 0);
        stop.send_replace(true);
        assert!(!runtime.schedule_network_restart(stopped, async { panic!("stopped runtime") }));
    }
}

#[tokio::test(start_paused = true)]
async fn stopping_a_network_restart_cancels_its_in_progress_work() {
    use std::sync::atomic::AtomicUsize;
    let runtime = Runtime::default();
    let (stop, stopped) = tokio::sync::watch::channel(false);
    let (started, running) = tokio::sync::oneshot::channel();
    let calls = Arc::new(AtomicUsize::new(0));
    let count = calls.clone();
    assert!(runtime.schedule_network_restart(stopped, async move {
        started.send(()).unwrap();
        std::future::pending::<()>().await;
        count.fetch_add(1, Ordering::SeqCst);
    }));
    tokio::task::yield_now().await;
    tokio::time::advance(std::time::Duration::from_millis(800)).await;
    running.await.unwrap();
    stop.send_replace(true);
    tokio::task::yield_now().await;
    assert!(
        runtime
            .network_restart
            .lock()
            .unwrap()
            .as_ref()
            .unwrap()
            .is_finished()
    );
    assert_eq!(calls.load(Ordering::SeqCst), 0);
}

#[tokio::test(start_paused = true)]
async fn receiver_starts_without_http_and_retries_when_platform_permissions_change() {
    use std::sync::atomic::{AtomicBool, AtomicUsize};
    let _runtime = TEST_LOCK.lock().await;
    let directory = plain_libs::temporary::tempdir().unwrap();
    let prefs = Arc::new(
        crate::features::prefs::Prefs::load(&directory.path().join("prefs.json")).unwrap(),
    );
    prefs.set("client_id", "706c6169-89ad-886b-9a4d-ac76b25c31f1").unwrap();
    prefs
        .set("mdns_hostname", "fixture-resident-receiver.local")
        .unwrap();
    let server = crate::test_runtime::Core::start(
        directory.path(),
        &plain_libs::utils::base64::base64_encode(&[8; 32]),
        prefs,
    )
    .unwrap();
    let state = server.runtime_state();
    let (generation, mut requests) = crate::test_support::HostRequests::connect(&state.host);
    let granted = Arc::new(AtomicBool::new(false));
    let calls = Arc::new(AtomicUsize::new(0));
    let host = state.host.clone();
    let permission = granted.clone();
    let sampled = calls.clone();
    let responder = tokio::spawn(async move {
        while let Some(request) = requests.recv().await {
            let result = match request["method"].as_str().unwrap() {
                "mdnsMulticast" => {
                    if request["params"]["acquire"] == true {
                        sampled.fetch_add(1, Ordering::SeqCst);
                    }
                    json!(
                        request["params"]["acquire"] == false || permission.load(Ordering::SeqCst)
                    )
                }
                method => panic!("unexpected host method {method}"),
            };
            host.reply(generation, json!({"id":request["id"],"result":result}))
                .unwrap();
        }
    });
    Runtime::host_connected(state.clone(), generation.wrapping_sub(1)).await;
    assert_eq!(calls.load(Ordering::SeqCst), 0);
    Runtime::host_connected(state.clone(), generation).await;
    assert_eq!(state.mdns.snapshot()["receiver"], false);
    granted.store(true, Ordering::SeqCst);
    state.mdns.permissions_changed(state.clone());
    tokio::task::yield_now().await;
    tokio::time::advance(std::time::Duration::from_millis(800)).await;
    let pending = state.mdns.network_restart.lock().unwrap().take().unwrap();
    tokio::time::timeout(std::time::Duration::from_secs(1), pending)
        .await
        .unwrap()
        .unwrap();
    let snapshot = state.mdns.snapshot();
    assert_eq!(snapshot["receiver"], true);
    assert_eq!(snapshot["published"], false);
    assert_eq!(snapshot["scanning"], false);
    assert_eq!(calls.load(Ordering::SeqCst), 2);
    state.mdns.permissions_changed(state.clone());
    tokio::time::advance(std::time::Duration::from_secs(1)).await;
    assert_eq!(calls.load(Ordering::SeqCst), 2);
    server.shutdown().await;
    assert!(OWNER.lock().unwrap().is_none());
    responder.abort();
}

#[tokio::test]
async fn discovery_requests_multicast_permission_without_querying_capabilities() {
    let _runtime = TEST_LOCK.lock().await;
    let directory = plain_libs::temporary::tempdir().unwrap();
    let token = plain_libs::utils::base64::base64_encode(&[17; 32]);
    let prefs = Arc::new(
        crate::features::prefs::Prefs::load(&directory.path().join("prefs.json")).unwrap(),
    );
    prefs
        .set("client_id", "706c6169-3c9a-85fa-a79c-5c17af93e7ae")
        .unwrap();
    prefs
        .set("mdns_hostname", "fixture-discovery-permission.local")
        .unwrap();
    let server = crate::test_runtime::Core::start(directory.path(), &token, prefs).unwrap();
    let state = server.runtime_state();
    let (generation, mut incoming) = crate::test_support::HostRequests::connect(&state.host);
    let worker = tokio::spawn({
        let state = state.clone();
        async move { control(&state, Request::Publish {}).await }
    });
    let request = incoming.recv().await.unwrap();
    assert_eq!(request["method"], "mdnsMulticast");
    state
        .host
        .reply(generation, json!({"id":request["id"],"result":false}))
        .unwrap();
    assert!(worker.await.unwrap().is_err());
    assert!(incoming.try_recv().is_err());
    assert_eq!(state.mdns.snapshot()["receiver"], false);
    state.host.disconnect(generation);
    server.shutdown().await;
}

#[tokio::test]
async fn inactive_runtime_cleanup_and_updates_do_not_request_platform_capabilities() {
    use futures_util::FutureExt;
    let directory = plain_libs::temporary::tempdir().unwrap();
    let core = crate::test_runtime::Core::open(directory.path()).unwrap();
    let state = core.runtime_state();
    let (generation, mut requests) = crate::test_support::HostRequests::connect(&state.host);
    for request in [
        Request::Update {},
        Request::Restart {},
        Request::Stop {},
        Request::Unpublish {},
    ] {
        state
            .mdns
            .execute(&state, request)
            .now_or_never()
            .expect("Inactive runtime commands must complete without a host request")
            .unwrap();
    }
    assert!(requests.try_recv().is_err());
    state.host.disconnect(generation);
    core.stop_core().await;
}

#[tokio::test]
async fn refused_or_canceled_multicast_grants_release_the_next_acquisition() {
    let _runtime = TEST_LOCK.lock().await;
    for (canceled, reuse_runtime) in [(false, false), (true, false), (true, true)] {
        let directory = plain_libs::temporary::tempdir().unwrap();
        let core = crate::test_runtime::Core::open(directory.path()).unwrap();
        let state = core.runtime_state();
        state.prefs.set("client_id", "706c6169-0c18-8a4f-bf12-2bffc28a687a").unwrap();
        state
            .prefs
            .set("mdns_hostname", "fixture-mdns-grant.local")
            .unwrap();
        let first = Arc::new(Runtime::default());
        let second = if reuse_runtime {
            first.clone()
        } else {
            Arc::new(Runtime::default())
        };
        let (generation, mut requests) = state.host.connect();
        let pending = tokio::spawn({
            let first = first.clone();
            let state = state.clone();
            async move { first.initialize(&state).await }
        });
        let request = tokio::time::timeout(std::time::Duration::from_secs(2), requests.recv())
            .await
            .unwrap()
            .unwrap();
        assert_eq!(request["method"], "mdnsMulticast");
        assert_eq!(request["params"]["acquire"], true);
        if canceled {
            pending.abort();
            assert!(pending.await.unwrap_err().is_cancelled());
        } else {
            state
                .host
                .reply(generation, json!({"id":request["id"],"result":false}))
                .unwrap();
            assert!(pending.await.unwrap().is_err());
        }
        if canceled {
            let release = requests.try_recv().unwrap();
            assert_eq!(release["method"], "mdnsMulticast");
            assert_eq!(release["params"]["acquire"], false);
            assert_eq!(release["params"]["lease"], request["params"]["lease"]);
            let mut leases = crate::infrastructure::host::multicast::MulticastLeases::default();
            assert!(
                leases
                    .without_platform_lock(release["params"].clone())
                    .unwrap()
            );
            assert!(
                !leases
                    .without_platform_lock(request["params"].clone())
                    .unwrap()
            );
        }
        assert!(requests.try_recv().is_err());
        let host = state.host.clone();
        let previous_lease = request["params"]["lease"].clone();
        let responder = tokio::spawn(async move {
            while let Some(request) = requests.recv().await {
                assert_eq!(request["method"], "mdnsMulticast");
                if request["params"]["acquire"] == true {
                    assert_ne!(request["params"]["lease"], previous_lease);
                }
                host.reply(generation, json!({"id":request["id"],"result":true}))
                    .unwrap();
            }
        });
        let result = second.initialize(&state).await;
        first.close(&state.host).await;
        second.close(&state.host).await;
        state.host.disconnect(generation);
        responder.await.unwrap();
        core.stop_core().await;
        assert!(
            result.is_ok(),
            "A rejected or canceled grant must not own the global runtime: {result:?}"
        );
    }
}

#[tokio::test]
async fn canceled_multicast_release_leaves_the_next_runtime_available() {
    let _runtime = TEST_LOCK.lock().await;
    let directory = plain_libs::temporary::tempdir().unwrap();
    let core = crate::test_runtime::Core::open(directory.path()).unwrap();
    let state = core.runtime_state();
    state
        .prefs
        .set("client_id", "706c6169-7ab2-84f9-a3b8-88bad7cee04c")
        .unwrap();
    state
        .prefs
        .set("mdns_hostname", "fixture-mdns-release.local")
        .unwrap();
    let first = Arc::new(Runtime::default());
    let second = Arc::new(Runtime::default());
    let (generation, mut requests) = state.host.connect();
    let starting = tokio::spawn({
        let first = first.clone();
        let state = state.clone();
        async move { first.initialize(&state).await }
    });
    let acquire = requests.recv().await.unwrap();
    assert_eq!(acquire["params"]["acquire"], true);
    state
        .host
        .reply(generation, json!({"id":acquire["id"],"result":true}))
        .unwrap();
    starting.await.unwrap().unwrap();
    let closing = tokio::spawn({
        let first = first.clone();
        let host = state.host.clone();
        async move { first.close(&host).await }
    });
    let release = requests.recv().await.unwrap();
    assert_eq!(release["params"]["acquire"], false);
    closing.abort();
    assert!(closing.await.unwrap_err().is_cancelled());
    assert_eq!(first.snapshot()["receiver"], false);
    let host = state.host.clone();
    let responder = tokio::spawn(async move {
        while let Some(request) = requests.recv().await {
            host.reply(generation, json!({"id":request["id"],"result":true}))
                .unwrap();
        }
    });
    let result = second.initialize(&state).await;
    first.close(&state.host).await;
    second.close(&state.host).await;
    state.host.disconnect(generation);
    responder.await.unwrap();
    core.stop_core().await;
    assert!(
        result.is_ok(),
        "A canceled release must not retain the global runtime: {result:?}"
    );
}

#[tokio::test]
async fn dropping_a_tokio_runtime_releases_its_granted_owner_and_multicast_lease() {
    let _runtime = TEST_LOCK.lock().await;
    let directory = plain_libs::temporary::tempdir().unwrap();
    let core = crate::test_runtime::Core::open(directory.path()).unwrap();
    let state = core.runtime_state();
    state
        .prefs
        .set("mdns_hostname", "fixture-runtime-drop.local")
        .unwrap();
    let (generation, mut requests) = state.host.connect();
    let ending = tokio::task::spawn_blocking({
        let state = state.clone();
        move || {
            let runtime = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .unwrap();
            runtime.block_on(async {
                let owner = Arc::new(Runtime::default());
                owner.initialize(&state).await.unwrap();
                tokio::spawn(async move {
                    let _owner = owner;
                    std::future::pending::<()>().await;
                });
            });
        }
    });
    let acquire = tokio::time::timeout(std::time::Duration::from_secs(5), requests.recv())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(acquire["method"], "mdnsMulticast");
    assert_eq!(acquire["params"]["acquire"], true);
    state
        .host
        .reply(generation, json!({"id":acquire["id"],"result":true}))
        .unwrap();
    ending.await.unwrap();
    let release = tokio::time::timeout(std::time::Duration::from_secs(5), requests.recv())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(release["method"], "mdnsMulticast");
    assert_eq!(release["params"]["acquire"], false);
    assert_eq!(release["params"]["lease"], acquire["params"]["lease"]);
    assert!(OWNER.lock().unwrap().is_none());
    assert!(!host_responder::is_running());
    let next = Arc::new(Runtime::default());
    let starting = tokio::spawn({
        let state = state.clone();
        let next = next.clone();
        async move { next.initialize(&state).await }
    });
    let acquire = tokio::time::timeout(std::time::Duration::from_secs(5), requests.recv())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(acquire["params"]["acquire"], true);
    assert_ne!(release["params"]["lease"], acquire["params"]["lease"]);
    state
        .host
        .reply(generation, json!({"id":acquire["id"],"result":true}))
        .unwrap();
    starting.await.unwrap().unwrap();
    let closing = tokio::spawn({
        let host = state.host.clone();
        async move { next.close(&host).await }
    });
    let release = tokio::time::timeout(std::time::Duration::from_secs(5), requests.recv())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(release["params"]["acquire"], false);
    assert_eq!(release["params"]["lease"], acquire["params"]["lease"]);
    state
        .host
        .reply(generation, json!({"id":release["id"],"result":true}))
        .unwrap();
    closing.await.unwrap();
    assert!(OWNER.lock().unwrap().is_none());
    state.host.disconnect(generation);
    core.stop_core().await;
}

#[tokio::test]
async fn concurrent_permission_grants_keep_the_winning_owner_and_release_only_the_loser() {
    let _runtime = TEST_LOCK.lock().await;
    let directory = plain_libs::temporary::tempdir().unwrap();
    let core = crate::test_runtime::Core::open(directory.path()).unwrap();
    let state = core.runtime_state();
    state
        .prefs
        .set("mdns_hostname", "fixture-concurrent-grants.local")
        .unwrap();
    let (generation, mut requests) = state.host.connect();
    let first = Arc::new(Runtime::default());
    let second = Arc::new(Runtime::default());
    let start_first = tokio::spawn({
        let first = first.clone();
        let state = state.clone();
        async move { first.initialize(&state).await }
    });
    let acquire_first = tokio::time::timeout(std::time::Duration::from_secs(5), requests.recv())
        .await
        .unwrap()
        .unwrap();
    let start_second = tokio::spawn({
        let second = second.clone();
        let state = state.clone();
        async move { second.initialize(&state).await }
    });
    let acquire_second = tokio::time::timeout(std::time::Duration::from_secs(5), requests.recv())
        .await
        .unwrap()
        .unwrap();
    assert!(OWNER.lock().unwrap().is_none());
    assert_ne!(
        acquire_first["params"]["lease"],
        acquire_second["params"]["lease"]
    );
    state
        .host
        .reply(generation, json!({"id":acquire_first["id"],"result":true}))
        .unwrap();
    start_first.await.unwrap().unwrap();
    state
        .host
        .reply(generation, json!({"id":acquire_second["id"],"result":true}))
        .unwrap();
    assert!(
        start_second
            .await
            .unwrap()
            .unwrap_err()
            .to_string()
            .contains("mDNS is owned by another runtime")
    );
    let canceled = requests.try_recv().unwrap();
    assert_eq!(canceled["params"]["acquire"], false);
    assert_eq!(
        canceled["params"]["lease"],
        acquire_second["params"]["lease"]
    );
    assert_eq!(
        OWNER.lock().unwrap().as_deref(),
        acquire_first["params"]["lease"].as_str()
    );
    assert_eq!(first.snapshot()["receiver"], true);
    assert_eq!(second.snapshot()["receiver"], false);
    assert!(host_responder::is_running());
    let closing = tokio::spawn({
        let host = state.host.clone();
        async move { first.close(&host).await }
    });
    let release = tokio::time::timeout(std::time::Duration::from_secs(5), requests.recv())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(release["params"]["acquire"], false);
    assert_eq!(release["params"]["lease"], acquire_first["params"]["lease"]);
    state
        .host
        .reply(generation, json!({"id":release["id"],"result":true}))
        .unwrap();
    closing.await.unwrap();
    assert!(OWNER.lock().unwrap().is_none());
    assert!(!host_responder::is_running());
    state.host.disconnect(generation);
    core.stop_core().await;
}

#[tokio::test(start_paused = true)]
async fn first_launch_and_network_changes_wait_for_local_discovery_consent() {
    let _guard = TEST_LOCK.lock().await;
    let directory = plain_libs::temporary::tempdir().unwrap();
    let prefs = Arc::new(
        crate::features::prefs::Prefs::load(&directory.path().join("prefs.json")).unwrap(),
    );
    prefs
        .set("client_id", "706c6169-89ad-886b-9a4d-ac76b25c31f1")
        .unwrap();
    prefs
        .set("mdns_hostname", "fixture-first-launch.local")
        .unwrap();
    let core = crate::test_runtime::Core::start(
        directory.path(),
        &plain_libs::utils::base64::base64_encode(&[8; 32]),
        prefs,
    )
    .unwrap();
    let mut state = core.runtime_state();
    state.mdns = Arc::new(Runtime {
        requires_discovery_opt_in: true,
        ..Runtime::default()
    });
    let (generation, mut requests) = crate::test_support::HostRequests::connect(&state.host);
    let mut startup = Box::pin(Runtime::host_connected(state.clone(), generation));
    use futures_util::FutureExt;
    assert!(
        startup.as_mut().now_or_never().is_some(),
        "first launch requested multicast access"
    );
    state.mdns.network_changed(state.clone());
    state.mdns.permissions_changed(state.clone());
    tokio::task::yield_now().await;
    tokio::time::advance(std::time::Duration::from_secs(1)).await;
    tokio::task::yield_now().await;
    assert!(requests.try_recv().is_err());
    assert_eq!(state.mdns.snapshot()["receiver"], false);
    assert!(state.mdns.execute(&state, Request::Start {}).await.is_err());
    assert!(requests.try_recv().is_err());
    let key = crate::features::prefs::pref_keys::LAN_DISCOVERY_ENABLED;
    assert_eq!(state.prefs.get::<bool>(key).unwrap(), None);
    state
        .mdns
        .local_network_permission(&state, false)
        .await
        .unwrap();
    assert_eq!(state.prefs.get::<bool>(key).unwrap(), None);
    state
        .mdns
        .local_network_permission(&state, true)
        .await
        .unwrap();
    assert_eq!(state.prefs.get::<bool>(key).unwrap(), Some(true));
    assert!(!crate::features::prefs::pref_keys::readable(key, true, &[]));
    assert!(!crate::features::prefs::pref_keys::writable(key, true, &[]));
    let host = state.host.clone();
    let replies = tokio::spawn(async move {
        while let Some(request) = requests.recv().await {
            assert!(matches!(
                request["method"].as_str(),
                Some("bonjourAccess" | "mdnsMulticast")
            ));
            host.reply(generation, json!({"id": request["id"], "result": true}))
                .unwrap();
        }
    });
    Runtime::host_connected(state.clone(), generation).await;
    assert_eq!(state.mdns.snapshot()["receiver"], true);
    state.mdns.execute(&state, Request::Start {}).await.unwrap();
    state.mdns.execute(&state, Request::Stop {}).await.unwrap();
    assert_eq!(state.mdns.snapshot()["receiver"], true);
    state
        .mdns
        .local_network_permission(&state, false)
        .await
        .unwrap();
    assert_eq!(state.mdns.snapshot()["receiver"], false);
    replies.abort();
    core.shutdown().await;
}
