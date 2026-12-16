use super::*;
use crate::graphql::executor::{RequestContext, execute_graphql, subscription_stream};
use plain_graphql::Request;
use plain_libs::serde_json::json;
use plain_rs::features::{
    services::sessions,
    sessions::{SessionType, token_key},
};
use tokio::time::{Duration, timeout};

#[tokio::test]
async fn hardware_uses_api_permissions_and_scopes_sessions_to_the_authenticated_client() {
    let dir = plain_libs::temporary::tempdir().unwrap();
    let server = crate::server::ContentServer::open(dir.path()).unwrap();
    let state = server.runtime_state();
    let fixture = crate::test_support::hardware_host(&state);
    let caller = |id: String, key: Vec<u8>| {
        RequestContext::authenticated_remote(state.clone(), id).with_verified_session(key)
    };
    let token = sessions::create(&state, "Token fixture".into()).unwrap();
    let token_context = caller(
        token.client_id.clone(),
        token_key(&token.token).unwrap().to_vec(),
    );

    let login = |name: &str| {
        let mut session = sessions::create(&state, name.into()).unwrap();
        session.r#type = SessionType::Login;
        state.db.session_save(&session).unwrap();
        let key = token_key(&session.token).unwrap().to_vec();
        (
            session.client_id.clone(),
            caller(session.client_id, key.clone()),
            key,
        )
    };
    let (id, desktop, key) = login("Desktop");
    let (browser_id, browser, _) = login("Browser");
    let (other_id, other, _) = login("Other desktop");
    let (phone_id, phone, phone_key) = login("Phone");

    let run = |document: &str, context: RequestContext| {
        execute_graphql(&state.public, Request::new(document), context)
    };
    let start = "mutation { startHardwareSession(type: SPEAKER) { id peerId type status } }";
    let local = RequestContext::local(state.clone());
    let enable = r#"mutation { setPref(key:"api_permissions",value:{HARDWARE_SPEAKER:true}) }"#;
    let disable = r#"mutation { setPref(key:"api_permissions",value:{HARDWARE_SPEAKER:false}) }"#;
    for ctx in [&desktop, &phone, &browser, &token_context] {
        assert!(!run(start, ctx.clone()).await.errors.is_empty());
    }
    assert!(!run(enable, desktop.clone()).await.errors.is_empty());
    assert!(run(enable, local.clone()).await.errors.is_empty());
    assert!(!run(start, local.clone()).await.errors.is_empty());
    for (client, ctx) in [(&browser_id, &browser), (&token.client_id, &token_context)] {
        let response = run(start, ctx.clone()).await;
        assert!(response.errors.is_empty(), "{response:?}");
        let data = response.data.into_json().unwrap();
        assert_eq!(data["startHardwareSession"]["peerId"], client.as_str());
        let stop = format!(
            "mutation {{ stopHardwareSession(id:{}) }}",
            data["startHardwareSession"]["id"]
        );
        assert_eq!(
            run(&stop, ctx.clone()).await.data.into_json().unwrap()["stopHardwareSession"],
            true
        );
    }

    let ready = tokio::sync::watch::channel(false);
    let document = Request::new("subscription { hardwareSessionChanged { status closeReason } }");
    assert_eq!(
        super::super::operation::spec(&document).unwrap().field,
        "hardwareSessionChanged"
    );
    let mut waiting = subscription_stream(
        state.clone(),
        document.data(super::super::session::SubscriptionReady(ready.0)),
        desktop.clone(),
    );
    let receive =
        tokio::spawn(async move { waiting.next().await.map(|r| r.data.into_json().unwrap()) });
    let mut opened = ready.1;
    timeout(Duration::from_secs(2), opened.wait_for(|ready| *ready))
        .await
        .unwrap()
        .unwrap();
    let response = run(start, desktop.clone()).await;
    assert!(response.errors.is_empty(), "{:?}", response.errors);
    let result = response.data.into_json().unwrap();
    assert_eq!(result["startHardwareSession"]["status"], "READY");
    assert_eq!(result["startHardwareSession"]["peerId"], id);
    assert_eq!(
        timeout(Duration::from_secs(2), receive)
            .await
            .unwrap()
            .unwrap()
            .unwrap()["hardwareSessionChanged"]["status"],
        "READY"
    );

    let visible = "{ hardwareSessions { id } }";
    assert_eq!(
        run(visible, other.clone()).await.data.into_json().unwrap()["hardwareSessions"],
        json!([])
    );
    assert_eq!(
        run(visible, local.clone()).await.data.into_json().unwrap()["hardwareSessions"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    let stop = format!(
        "mutation {{ stopHardwareSession(id:{}) }}",
        result["startHardwareSession"]["id"]
    );
    assert_eq!(
        run(&stop, other.clone()).await.data.into_json().unwrap()["stopHardwareSession"],
        false
    );
    let session_id = result["startHardwareSession"]["id"].as_str().unwrap();
    assert!(state.hardware_sharing.claim(session_id, &other_id).is_err());
    assert_eq!(
        state
            .hardware_sharing
            .claim(session_id, &id)
            .unwrap()
            .status,
        Status::Active
    );
    assert!(state.hardware_sharing.claim(session_id, &id).is_err());
    for kind in ["MICROPHONE", "CAMERA"] {
        let request = start.replace("SPEAKER", kind);
        assert!(!run(&request, desktop.clone()).await.errors.is_empty());
        let grant = enable.replace("SPEAKER", kind);
        assert!(!run(&grant, desktop.clone()).await.errors.is_empty());
        assert!(run(&grant, local.clone()).await.errors.is_empty());
        let result = run(&request, desktop.clone())
            .await
            .data
            .into_json()
            .unwrap();
        assert_eq!(result["startHardwareSession"]["type"], kind);
        let input = result["startHardwareSession"]["id"].as_str().unwrap();
        let flip = format!(
            r#"mutation {{ setCameraFacing(id: "{input}", facing: FRONT) {{ facing availableFacings minZoomPercent maxZoomPercent zoomPercent torchAvailable torch }} }}"#
        );
        assert!(!run(&flip, desktop.clone()).await.errors.is_empty());
        let mut readiness = state.hardware_sharing.subscribe();
        state.hardware_sharing.claim(input, &id).unwrap();
        assert!(!run(&flip, desktop.clone()).await.errors.is_empty());
        if kind == "CAMERA" {
            use CameraFacing::{Back, Front};
            let sharing = &state.hardware_sharing;
            let mut commands = sharing
                .attach_camera(input, &id, vec![Back, Front])
                .unwrap();
            let controls = format!(
                r#"mutation {{ setCameraZoom(id: "{input}", zoomPercent: 200) {{ facing zoomPercent torch }} }}"#
            );
            assert!(!run(&controls, desktop.clone()).await.errors.is_empty());
            assert!(readiness.try_recv().is_err());
            let first = sharing.camera_frame(input, &id, Back).unwrap();
            assert_eq!(readiness.try_recv().unwrap(), first);
            assert_eq!(
                run(&controls, desktop.clone())
                    .await
                    .data
                    .into_json()
                    .unwrap()["setCameraZoom"],
                json!({"facing":"BACK","zoomPercent":200,"torch":true})
            );
            assert!(
                !run(
                    &controls.replace("zoomPercent: 200", "zoomPercent: 0"),
                    desktop.clone()
                )
                .await
                .errors
                .is_empty()
            );
            for operation in [
                format!(
                    r#"query {{ cameraControls(id: "{input}") {{ minZoomPercent maxZoomPercent }} }}"#
                ),
                format!(
                    r#"mutation {{ setCameraTorch(id: "{input}", enabled: true) {{ torch }} }}"#
                ),
                format!(r#"mutation {{ requestCameraKeyFrame(id: "{input}") }}"#),
                controls.replace("zoomPercent: 200", "zoomPercent: 50"),
            ] {
                assert!(run(&operation, desktop.clone()).await.errors.is_empty());
                assert!(!run(&operation, other.clone()).await.errors.is_empty());
            }
            for denied in [&other, &local, &token_context] {
                assert!(!run(&flip, denied.clone()).await.errors.is_empty());
                assert!(!run(&controls, denied.clone()).await.errors.is_empty());
            }
            assert!(commands.try_recv().is_err());
            let mut events = sharing.subscribe();
            let mut change = Box::pin(run(&flip, desktop.clone()));
            let command = tokio::select! {
                reply = &mut change => panic!("premature reply: {:?}", reply.errors),
                command = commands.recv() => command.unwrap(),
            };
            assert_eq!(command.facing, Front);
            assert!(!run(&controls, desktop.clone()).await.errors.is_empty());
            assert!(events.try_recv().is_err());
            let confirmed = sharing.camera_frame(input, &id, Front).unwrap();
            command.reply.send(confirmed.clone()).unwrap();
            assert_eq!(events.try_recv().unwrap(), confirmed);
            let response = change.await.data.into_json().unwrap();
            assert_eq!(
                run(&controls, desktop.clone())
                    .await
                    .data
                    .into_json()
                    .unwrap()["setCameraZoom"]["facing"],
                "FRONT"
            );
            assert_eq!(
                response["setCameraFacing"],
                json!({
                    "facing":"FRONT","availableFacings":["BACK","FRONT"],
                    "minZoomPercent":50,"maxZoomPercent":400,"zoomPercent":200,
                    "torchAvailable":true,"torch":true
                })
            );
        }
        assert!(!run(&request, desktop.clone()).await.errors.is_empty());
    }
    assert_eq!(state.hardware_sharing.snapshot(Some(&id)).len(), 3);
    for kind in ["MICROPHONE", "CAMERA"] {
        let mut changes = state.hardware_sharing.subscribe();
        assert!(
            run(&disable.replace("SPEAKER", kind), local.clone())
                .await
                .errors
                .is_empty()
        );
        let closed = changes.try_recv().unwrap();
        assert_eq!(closed.status, Status::Closed(CloseReason::Revoked));
        let active = state.hardware_sharing.snapshot(Some(&id));
        assert_eq!(active.len(), if kind == "MICROPHONE" { 2 } else { 1 });
        assert!(
            active
                .iter()
                .any(|s| s.id == session_id && s.status == Status::Active)
        );
    }
    let mut changes = state.hardware_sharing.subscribe();
    assert!(run(disable, local.clone()).await.errors.is_empty());
    assert_eq!(
        timeout(Duration::from_secs(2), changes.recv())
            .await
            .unwrap()
            .unwrap()
            .status,
        Status::Closed(CloseReason::Revoked)
    );
    assert_eq!(
        run(visible, local).await.data.into_json().unwrap()["hardwareSessions"],
        json!([])
    );
    assert!(!run(start, desktop).await.errors.is_empty());

    assert!(
        run(enable, RequestContext::local(state.clone()))
            .await
            .errors
            .is_empty()
    );
    let impersonated_phone = caller(phone_id.clone(), vec![0; phone_key.len()]);
    assert!(!run(start, impersonated_phone).await.errors.is_empty());
    let response = run(start, phone.clone()).await;
    assert!(
        response.errors.is_empty(),
        "phone should be admitted: {:?}",
        response.errors
    );
    let result = response.data.into_json().unwrap();
    assert_eq!(result["startHardwareSession"]["status"], "READY");
    assert_eq!(result["startHardwareSession"]["peerId"], phone_id);
    let stop = format!(
        "mutation {{ stopHardwareSession(id:{}) }}",
        result["startHardwareSession"]["id"]
    );
    assert_eq!(
        run(&stop, phone).await.data.into_json().unwrap()["stopHardwareSession"],
        true
    );
    let response = run(start, caller(id.clone(), key)).await;
    let result = response.data.into_json().unwrap();
    let session = result["startHardwareSession"]["id"].as_str().unwrap();
    state.hardware_sharing.claim(session, &id).unwrap();
    assert_eq!(
        timeout(Duration::from_secs(2), changes.recv())
            .await
            .unwrap()
            .unwrap()
            .status,
        Status::Ready
    );
    assert_eq!(
        timeout(Duration::from_secs(2), changes.recv())
            .await
            .unwrap()
            .unwrap()
            .status,
        Status::Closed(CloseReason::Stopped)
    );
    assert!(sessions::delete(&state, &id).unwrap());
    assert_eq!(
        timeout(Duration::from_secs(2), changes.recv())
            .await
            .unwrap()
            .unwrap()
            .status,
        Status::Ready
    );
    assert_eq!(
        timeout(Duration::from_secs(2), changes.recv())
            .await
            .unwrap()
            .unwrap()
            .status,
        Status::Active
    );
    assert_eq!(
        timeout(Duration::from_secs(2), changes.recv())
            .await
            .unwrap()
            .unwrap()
            .status,
        Status::Closed(CloseReason::Revoked)
    );
    fixture.abort();
}
