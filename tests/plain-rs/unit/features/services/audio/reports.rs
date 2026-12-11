use super::*;
use crate::test_runtime::Core as ContentServer;
use plain_libs::serde_json::json;
use std::sync::Arc;

#[tokio::test]
async fn completion_fact_dispatches_once_and_never_rebroadcasts_the_platform_event() {
    let dir = plain_libs::temporary::tempdir().unwrap();
    let server = ContentServer::start(
        dir.path(),
        &plain_libs::utils::base64::base64_encode(&[9; 32]),
        Arc::new(crate::features::prefs::Prefs::load(&dir.path().join("prefs.json")).unwrap()),
    )
    .unwrap();
    let state = server.runtime_state();
    state.db.restore_audio_current().unwrap();
    let (generation, mut requests) = state.host.connect();
    state
        .audio
        .run_playback(|db, _| playback::snapshot(db))
        .await
        .unwrap();
    let playback = playback::prepare_track(&state.db, &AudioTrack::from_path_stem("one")).unwrap();
    let host = state.host.clone();
    let responder = tokio::spawn(async move {
        let request = requests.recv().await.unwrap();
        assert_eq!(request["method"], "audioEngineCommand");
        assert_eq!(request["params"]["action"], "PAUSE");
        let mut report = request["params"]["playback"].clone();
        report["loaded"] = json!(false);
        host.reply(generation, json!({"id":request["id"],"result":report}))
            .unwrap();
        requests
    });
    let mut events = state.events.subscribe();
    let payload = json!({"path":"one","revision":playback.revision}).to_string();
    assert!(
        accept(&state, generation, "AUDIO_COMPLETED_REPORTED", &payload)
            .await
            .unwrap()
    );
    assert!(events.try_recv().is_err());
    let mut requests = responder.await.unwrap();
    assert_eq!(requests.try_recv().unwrap()["method"], "audioLibraryRefresh");
    assert!(
        accept(&state, generation, "AUDIO_COMPLETED_REPORTED", &payload)
            .await
            .unwrap()
    );
    assert!(events.try_recv().is_err());
    assert!(requests.try_recv().is_err());
    assert!(
        accept(
            &state,
            generation,
            "AUDIO_COMPLETED_REPORTED",
            r#"{"path":"one","revision":-1}"#
        )
        .await
        .is_err()
    );
    assert!(
        accept(
            &state,
            generation,
            "AUDIO_COMPLETED_REPORTED",
            r#"{"path":"","revision":1}"#
        )
        .await
        .is_err()
    );
    state.host.disconnect(generation);
    assert!(
        accept(&state, generation, "AUDIO_COMPLETED_REPORTED", &payload)
            .await
            .is_err()
    );
}

#[tokio::test]
async fn a_direct_host_start_notifies_the_library_once_without_echoing_the_sdk_fact() {
    let dir = plain_libs::temporary::tempdir().unwrap();
    let server = ContentServer::start(
        dir.path(),
        &plain_libs::utils::base64::base64_encode(&[9; 32]),
        Arc::new(crate::features::prefs::Prefs::load(&dir.path().join("prefs.json")).unwrap()),
    )
    .unwrap();
    let state = server.runtime_state();
    state.db.restore_audio_current().unwrap();
    state.db.use_platform_audio_catalog().unwrap();
    state
        .db
        .cache_platform_audio(
            &[crate::infrastructure::db::audio_catalog::AudioMedia {
                file_id: Some("track".into()),
                aliases: vec![],
                size_bytes: None,
                updated_at: None,
                track: AudioTrack::from_path_stem("one"),
            }],
            false,
        )
        .unwrap();
    let (generation, mut requests) = state.host.connect();
    state
        .audio
        .run_playback(|db, _| playback::prepare_track(db, &AudioTrack::from_path_stem("one")))
        .await
        .unwrap();
    let playback = playback::snapshot(&state.db).unwrap();
    let mut events = state.events.subscribe();
    let payload = json!({"path":"one","revision":playback.revision}).to_string();
    accept(&state, generation, "AUDIO_STARTED_REPORTED", &payload)
        .await
        .unwrap();
    let callback = requests.try_recv().unwrap();
    assert_eq!(callback["method"], "audioLibraryRefresh");
    state
        .host
        .reply(generation, json!({"id":callback["id"],"result":null}))
        .unwrap();
    assert!(events.try_recv().is_err());
    accept(&state, generation, "AUDIO_STARTED_REPORTED", &payload)
        .await
        .unwrap();
    assert!(events.try_recv().is_err());
    assert!(requests.try_recv().is_err());
}
