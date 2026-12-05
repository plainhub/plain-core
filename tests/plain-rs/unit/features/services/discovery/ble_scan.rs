use super::*;

fn pending(state: &CoreRuntime, owner: u64, id: &str) -> Pending {
    let scan = plain_libs::utils::uuid::Uuid::new_v4();
    state.ble_scans.report_state(owner, scan, true).unwrap();
    let client_id = id.to_string();
    let Step::Read { generation } = state.ble_scans.seen(&scan.to_string(), &client_id).unwrap()
    else {
        panic!("Expected a scheduled read");
    };
    Pending {
        scan: scan.to_string(),
        client_id,
        generation,
    }
}

#[tokio::test]
async fn inactive_and_replaced_scans_do_not_request_platform_reads() {
    let directory = plain_libs::temporary::tempdir().unwrap();
    let core = crate::test_runtime::Core::open(directory.path()).unwrap();
    let state = core.runtime_state();
    let (owner, mut requests) = crate::test_support::HostRequests::connect(&state.host);
    state.ble_scans.set_owner(owner);
    let canceled = pending(&state, owner, "706c6169-2d74-8e53-9a16-f08b62c591d3");
    state
        .ble_scans
        .report_state(owner, canceled.scan.parse().unwrap(), false)
        .unwrap();
    run(state.clone(), canceled).await;
    assert!(requests.try_recv().is_err());
    let replaced = pending(&state, owner, "706c6169-2d74-8e53-9a16-f08b62c591d3");
    let (replacement, mut requests) = crate::test_support::HostRequests::connect(&state.host);
    run(state.clone(), replaced).await;
    assert!(requests.try_recv().is_err());
    state.ble_scans.set_owner(replacement);
    core.stop_core().await;
}

#[tokio::test]
async fn stopping_cancels_the_active_read_and_discards_the_rest_of_the_queue() {
    let directory = plain_libs::temporary::tempdir().unwrap();
    let core = crate::test_runtime::Core::open(directory.path()).unwrap();
    let mut state = core.runtime_state();
    state.ble_scan = std::sync::Arc::new(Runtime::default());
    let (owner, mut requests) = crate::test_support::HostRequests::connect(&state.host);
    state.ble_scans.set_owner(owner);
    state.ble_scan.schedule(pending(
        &state,
        owner,
        "706c6169-2d74-8e53-9a16-f08b62c591d3",
    ));
    state.ble_scan.schedule(pending(
        &state,
        owner,
        "706c6169-b903-841f-a6ce-32d75908f4ab",
    ));
    let worker = tokio::spawn(work(state.clone()));
    let first = tokio::time::timeout(std::time::Duration::from_secs(3), requests.recv())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(first["method"], "bleScanRead");
    core.stop_core().await;
    tokio::time::timeout(std::time::Duration::from_secs(3), worker)
        .await
        .unwrap()
        .unwrap();
    assert!(state.ble_scan.queue.lock().unwrap().is_empty());
    assert!(requests.try_recv().is_err());
    assert!(state.nearby_devices.snapshot().devices.is_empty());
}

#[tokio::test]
async fn already_stopped_worker_discards_queued_reads_without_touching_the_platform() {
    let directory = plain_libs::temporary::tempdir().unwrap();
    let core = crate::test_runtime::Core::open(directory.path()).unwrap();
    let mut state = core.runtime_state();
    state.ble_scan = std::sync::Arc::new(Runtime::default());
    let (owner, mut requests) = crate::test_support::HostRequests::connect(&state.host);
    state.ble_scans.set_owner(owner);
    state.ble_scan.schedule(pending(
        &state,
        owner,
        "706c6169-2d74-8e53-9a16-f08b62c591d3",
    ));
    core.stop_core().await;
    work(state.clone()).await;
    assert!(state.ble_scan.queue.lock().unwrap().is_empty());
    assert!(requests.try_recv().is_err());
}

#[tokio::test]
async fn scheduled_read_supplies_canonical_request_and_checks_reply_identity() {
    for identity in [
        "706c6169-2d74-8e53-9a16-f08b62c591d3",
        "706c6169-b903-841f-a6ce-32d75908f4ab",
    ] {
        let directory = plain_libs::temporary::tempdir().unwrap();
        let core = crate::test_runtime::Core::open(directory.path()).unwrap();
        let state = core.runtime_state();
        let (owner, mut requests) = crate::test_support::HostRequests::connect(&state.host);
        let scan = plain_libs::utils::uuid::Uuid::new_v4();
        let client_id = "706c6169-2d74-8e53-9a16-f08b62c591d3".to_string();
        state.ble_scans.set_owner(owner);
        state.ble_scans.report_state(owner, scan, true).unwrap();
        let Step::Read { generation } =
            state.ble_scans.seen(&scan.to_string(), &client_id).unwrap()
        else {
            panic!("Expected a scheduled read");
        };
        let read = tokio::spawn(run(
            state.clone(),
            Pending {
                scan: scan.to_string(),
                client_id: client_id.clone(),
                generation,
            },
        ));
        let request = tokio::time::timeout(std::time::Duration::from_secs(3), requests.recv())
            .await
            .unwrap()
            .unwrap();
        assert_eq!(request["method"], "bleScanRead");
        assert_eq!(
            request["params"]["clientId"],
            "706c6169-2d74-8e53-9a16-f08b62c591d3"
        );
        let bytes = plain_libs::utils::base64::base64_decode(
            request["params"]["request"].as_str().unwrap(),
        );
        let (metadata, body) = crate::infrastructure::protocols::ble::nearby_parts(&bytes).unwrap();
        assert!(metadata.is_empty());
        assert_eq!(body, b"DISCOVER:");
        let payload = json!({
            "id": identity,
            "name": "Fixture",
            "port": 2443,
            "deviceType": "PHONE",
            "version": "1",
            "signaturePublicKey":"test-public-key","remoteAccess":false,"platform": "test",
        });
        state
            .host
            .reply(
                owner,
                json!({"id":request["id"],"result":{"payload":payload.to_string()}}),
            )
            .unwrap();
        read.await.unwrap();
        let devices = state.nearby_devices.snapshot().devices;
        if identity == "706c6169-2d74-8e53-9a16-f08b62c591d3" {
            assert_eq!(devices.len(), 1);
            assert_eq!(devices[0].id, identity);
        } else {
            assert!(devices.is_empty());
        }
        assert!(requests.try_recv().is_err());
        core.stop_core().await;
    }
}

#[tokio::test]
async fn repeated_ble_advertisement_refreshes_the_visible_device_without_another_read() {
    let directory = plain_libs::temporary::tempdir().unwrap();
    let core = crate::test_runtime::Core::open(directory.path()).unwrap();
    let state = core.runtime_state();
    let (owner, mut requests) = crate::test_support::HostRequests::connect(&state.host);
    state.ble_scans.set_owner(owner);
    let client_id = "706c6169-2d74-8e53-9a16-f08b62c591d3";
    let scan = pending(&state, owner, client_id);
    let id = scan.scan.clone();
    let read = tokio::spawn(run(state.clone(), scan));
    let request = tokio::time::timeout(std::time::Duration::from_secs(3), requests.recv())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(request["method"], "bleScanRead");
    let payload = json!({
        "id": client_id,
        "name": "BLE fixture",
        "port": 0,
        "deviceType": "COMPUTER",
        "version": "1",
        "signaturePublicKey": "test-public-key",
        "remoteAccess": false,
        "platform": "test",
    });
    state
        .host
        .reply(owner, json!({"id":request["id"],"result":{"payload":payload.to_string()}}))
        .unwrap();
    read.await.unwrap();
    let first = state.nearby_devices.snapshot();
    assert_eq!(first.devices.len(), 1);
    let mut lan = first.devices[0].clone();
    lan.name = "Current LAN name".into();
    lan.port = 2443;
    lan.remote_access = true;
    lan.discovery_methods = vec![DiscoveryMethod::Lan];
    Context::from(&state).seen(lan, true, false).unwrap();
    let before = state.nearby_devices.snapshot();
    tokio::time::sleep(std::time::Duration::from_millis(5100)).await;
    assert!(matches!(seen(&state, &id, client_id).await.unwrap(), Step::Emit { .. }));
    let after = state.nearby_devices.snapshot();
    assert!(after.devices[0].last_seen_at > before.devices[0].last_seen_at);
    assert_eq!(after.devices[0].name, "Current LAN name");
    assert_eq!(after.devices[0].port, 2443);
    assert!(after.devices[0].remote_access);
    assert_eq!(after.devices[0].discovery_methods, before.devices[0].discovery_methods);
    assert!(requests.try_recv().is_err());
    core.stop_core().await;
}
