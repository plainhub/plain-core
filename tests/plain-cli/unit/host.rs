use super::*;

#[path = "host/multi_device.rs"]
mod multi_device;

struct Directory(std::path::PathBuf);

impl Directory {
    fn new() -> Self {
        let path = std::env::temp_dir().join(plain_libs::utils::uuid::Uuid::new_v4().into_string());
        std::fs::create_dir(&path).unwrap();
        Self(path)
    }
}

impl Drop for Directory {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[tokio::test]
async fn access_primitives_report_capabilities_and_grants_without_an_app_business_row() {
    let directory = Directory::new();
    let core = Arc::new(ContentServer::open(&directory.0).unwrap());
    let runtime = Host::new(core.clone(), || vec![Capability::MediaScan]);
    assert_eq!(
        runtime
            .dispatch(
                "peerTransportCapabilities",
                plain_libs::serde_json::json!({})
            )
            .await
            .unwrap(),
        plain_libs::serde_json::json!([])
    );
    assert_eq!(
        runtime
            .dispatch("systemCapabilities", plain_libs::serde_json::json!({}))
            .await
            .unwrap(),
        plain_libs::serde_json::json!(["MEDIA_SCAN"])
    );
    let permissions = runtime
        .dispatch(
            "systemAccessFacts",
            plain_libs::serde_json::json!({"features":["IMAGES","VIDEOS","AUDIO","DOCS","FILES","SMS"]}),
        )
        .await
        .unwrap();
    assert_eq!(
        permissions,
        plain_libs::serde_json::json!({
            "granted": {"IMAGES":true,"VIDEOS":true,"AUDIO":true,"DOCS":true,"FILES":true,"SMS":false}
        })
    );
    assert!(
        runtime
            .dispatch("unregisteredMethod", plain_libs::serde_json::json!({}))
            .await
            .is_err()
    );
    assert!(
        runtime
            .dispatch("systemMountFacts", plain_libs::serde_json::json!({}))
            .await
            .is_err()
    );
    assert!(
        runtime
            .dispatch("systemDisksFacts", plain_libs::serde_json::json!({}))
            .await
            .is_err()
    );
    core.stop_core().await;
}

#[tokio::test]
async fn native_app_query_uses_startup_data_and_live_capabilities_without_public_listener() {
    let directory = Directory::new();
    let core = Arc::new(ContentServer::open(&directory.0).unwrap());
    let runtime = Arc::new(Host::new(core.clone(), || vec![Capability::MediaScan]));
    let runner = tokio::spawn(runtime.run());
    let response = core
        .native_graphql()
        .unwrap()
        .execute("query { app { appDir deviceType capabilities httpPort httpsPort } }".into())
        .await;
    assert!(response.errors.is_empty(), "{:?}", response.errors);
    let data = response.data.into_json().unwrap();
    assert_eq!(
        data["app"]["appDir"],
        directory.0.to_string_lossy().as_ref()
    );
    assert_eq!(data["app"]["deviceType"], "COMPUTER");
    assert_eq!(
        data["app"]["capabilities"],
        plain_libs::serde_json::json!([Capability::MediaScan])
    );
    assert_eq!(data["app"]["httpPort"], 0);
    assert_eq!(data["app"]["httpsPort"], 0);
    core.stop_core().await;
    runner.await.unwrap().unwrap();
}

#[tokio::test]
async fn native_file_resolution_uses_actual_os_read_authorization() {
    let directory = Directory::new();
    let path = directory.0.join("readable.txt");
    std::fs::write(&path, "actual bytes").unwrap();
    let core = Arc::new(ContentServer::open(&directory.0).unwrap());
    let runtime = Arc::new(Host::new(core.clone(), Vec::new));
    assert!(
        runtime
            .dispatch(
                "fileTaskAuthorize",
                plain_libs::serde_json::json!({"paths":[path]})
            )
            .await
            .is_err()
    );
    assert!(
        runtime
            .dispatch(
                "fileTaskAuthorize",
                plain_libs::serde_json::json!({"operation":"write","paths":[path]})
            )
            .await
            .is_err()
    );
    let runner = tokio::spawn(runtime.run());
    assert_eq!(
        core.resolve_native_file(path.to_str().unwrap())
            .await
            .unwrap(),
        path
    );
    let missing = directory.0.join("missing.txt");
    assert!(
        core.resolve_native_file(missing.to_str().unwrap())
            .await
            .is_err()
    );
    assert_eq!(std::fs::read(&path).unwrap(), b"actual bytes");
    core.stop_core().await;
    runner.await.unwrap().unwrap();
    assert!(
        core.resolve_native_file(path.to_str().unwrap())
            .await
            .is_err()
    );
}

#[tokio::test]
async fn media_buckets_are_served_by_the_core_catalog() {
    let directory = Directory::new();
    let core = Arc::new(ContentServer::open(&directory.0).unwrap());
    let path = directory.0.join("report.txt");
    core.native_media_catalog()
        .unwrap()
        .record_files(&[plain_rs::infrastructure::db::MediaFileMetadata {
            album: String::new(),
            album_artist: String::new(),

            data_type: plain_rs::features::enums::DataType::Doc,
            path: path.to_str().unwrap().into(),
            title: "Document title".into(),
            artist: String::new(),
            bucket_id: directory.0.to_str().unwrap().into(),
            size_bytes: 12,
            duration_ms: 0,
            width: 0,
            height: 0,
            rotation: 0,
            taken_at: None,
            created_at: "2026-10-13T00:00:00.000Z".into(),
            updated_at: "2026-10-13T00:00:00.000Z".into(),
        }])
        .unwrap();
    let runtime = Host::new(core.clone(), Vec::new);
    let runtime = Arc::new(runtime);
    let runner = tokio::spawn(runtime.clone().run());
    let response = core
        .native_graphql()
        .unwrap()
        .execute("query { mediaBuckets(type: DOC) { id name itemCount coverItems { path } } }".into())
        .await;
    assert!(response.errors.is_empty(), "{:?}", response.errors);
    let data = response.data.into_json().unwrap();
    assert_eq!(
        data["mediaBuckets"][0]["id"],
        directory.0.canonicalize().unwrap().to_str().unwrap()
    );
    assert_eq!(data["mediaBuckets"][0]["itemCount"], 1);
    assert_eq!(
        data["mediaBuckets"][0]["coverItems"][0]["path"],
        plain_libs::serde_json::json!(directory
            .0
            .canonicalize()
            .unwrap()
            .join(path.file_name().unwrap()))
    );
    core.stop_core().await;
    runner.await.unwrap().unwrap();
}

#[tokio::test]
async fn completion_scan_runs_directly_without_another_host_request() {
    let home = std::env::var_os("HOME")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")));
    let directory = Directory(home.join(plain_libs::utils::uuid::Uuid::new_v4().into_string()));
    std::fs::create_dir(&directory.0).unwrap();
    let core = Arc::new(ContentServer::open(&directory.0.as_path().join("core")).unwrap());
    crate::storage::configure_index(&core.runtime().db, std::slice::from_ref(&directory.0))
        .unwrap();
    core.native_media_catalog()
        .unwrap()
        .configure_scan_directories(None)
        .unwrap();
    let path = directory.0.as_path().join("completed.txt");
    std::fs::write(&path, b"completed file").unwrap();
    let runtime = Arc::new(Host::new(core.clone(), Vec::new));
    let mut calls = tokio::task::JoinSet::new();
    for _ in 0..32 {
        let runtime = runtime.clone();
        let path = path.clone();
        calls.spawn(async move {
            runtime
                .core
                .native_media_catalog()
                .unwrap()
                .scan_completed_files(plain_libs::serde_json::json!({"paths":[path]}))
                .await
        });
    }
    while let Some(result) = calls.join_next().await {
        assert!(result.unwrap().unwrap());
    }
    assert_eq!(
        core.native_media_catalog()
            .unwrap()
            .count(plain_rs::features::enums::DataType::Doc)
            .unwrap(),
        1
    );
    let missing = directory.0.as_path().join("missing.txt");
    assert!(
        core.native_media_catalog()
            .unwrap()
            .scan_completed_files(plain_libs::serde_json::json!({"paths":[missing]}))
            .await
            .is_err()
    );
    core.stop_core().await;
}

#[tokio::test]
async fn device_and_log_queries_use_the_headless_server_provider_without_a_legacy_context() {
    let directory = Directory::new();
    let logs = directory.0.join("logs");
    std::fs::create_dir_all(&logs).unwrap();
    std::fs::write(logs.join("latest.log"), "first\nsecond\n").unwrap();
    let core = Arc::new(ContentServer::open(&directory.0).unwrap());
    core.set_log_file(&logs.join("latest.log")).unwrap();
    let runtime = Arc::new(Host::new(core.clone(), Vec::new));
    let runner = tokio::spawn(runtime.run());
    let response = core.native_graphql().unwrap().execute("{ deviceInfo { platform cpuArch appVersion } deviceStatus { uptimeSec cpuUsage } appLogs(query:\"\",offset:0,limit:2) }".into()).await;
    assert!(response.errors.is_empty(), "{:?}", response.errors);
    let data = response.data.into_json().unwrap();
    assert_eq!(data["deviceInfo"]["cpuArch"], std::env::consts::ARCH);
    assert_eq!(
        data["appLogs"],
        plain_libs::serde_json::json!(["second", "first"])
    );
    let response = core
        .native_graphql()
        .unwrap()
        .execute("mutation { clearAppLogs }".into())
        .await;
    assert!(response.errors.is_empty(), "{:?}", response.errors);
    assert_eq!(
        std::fs::read(logs.join("latest.log")).unwrap(),
        Vec::<u8>::new()
    );
    core.stop_core().await;
    runner.await.unwrap().unwrap();
}

#[tokio::test]
async fn thumbnails_and_regular_file_probes_use_the_shared_media_engine() {
    let directory = Directory::new();
    let image_path = directory.0.join("photo.png");
    plain_libs::image::RgbImage::new(8, 4)
        .save(&image_path)
        .unwrap();
    let core = Arc::new(ContentServer::open(&directory.0).unwrap());
    core.native_media_catalog()
        .unwrap()
        .configure_scan_directories(None)
        .unwrap();
    let runtime = Arc::new(Host::new(core.clone(), Vec::new));
    let runner = tokio::spawn(runtime.clone().run());
    let state = core.runtime();
    let bytes = state
        .thumbnails
        .get(
            state,
            plain_rs::features::services::images::thumbnails::Request {
                path: image_path.to_string_lossy().into_owned(),
                width: 256,
                height: 256,
                center_crop: true,
                short_edge: None,
                file_id: String::new(),
                access_order: None,
                file_name: "photo.png".into(),
            },
        )
        .await
        .unwrap()
        .unwrap();
    let image = plain_libs::image::load_from_memory(&bytes).unwrap();
    assert_eq!((image.width(), image.height()), (8, 4));
    assert_eq!(bytes.as_ref(), std::fs::read(&image_path).unwrap());
    assert!(!plain_libs::filesystem::image_format::is_animated_image_or_svg(&image_path));
    core.stop_core().await;
    runner.await.unwrap().unwrap();
}

#[tokio::test]
async fn headless_dispatch_rejects_the_retired_image_metadata_operation() {
    let directory = Directory::new();
    let core = Arc::new(ContentServer::open(&directory.0).unwrap());
    let runtime = Host::new(core.clone(), Vec::new);
    assert!(
        runtime
            .dispatch(
                "systemImageFileInfo",
                plain_libs::serde_json::json!({"path":"photo.png"})
            )
            .await
            .is_err()
    );
    core.stop_core().await;
}

#[tokio::test]
async fn audio_queue_uses_the_registered_host_and_keeps_unindexed_playback_temporary() {
    let directory = plain_libs::temporary::tempdir().unwrap();
    let indexed = directory.path().join("indexed.mp3");
    let raw = directory.path().join("raw.mp3");
    let fixture = std::path::Path::new(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../plain-rs/testdata/audio-untagged.mp3"
    ));
    std::fs::copy(fixture, &indexed).unwrap();
    std::fs::copy(fixture, &raw).unwrap();
    let core = Arc::new(ContentServer::open(directory.path()).unwrap());
    let db = core.runtime().db.clone();
    let rows = db
        .record_media_files(&[plain_rs::infrastructure::db::MediaFileMetadata {
            album: String::new(),
            album_artist: String::new(),

            data_type: plain_rs::features::enums::DataType::Audio,
            path: indexed.to_string_lossy().into_owned(),
            title: "Indexed".into(),
            artist: "Artist".into(),
            bucket_id: String::new(),
            size_bytes: 1,
            duration_ms: 123,
            width: 0,
            height: 0,
            rotation: 0,
            taken_at: None,
            created_at: "2026-01-01T00:00:00.000Z".into(),
            updated_at: "2026-01-01T00:00:00.000Z".into(),
        }])
        .unwrap();
    let id = rows[0].id.clone();
    let runtime = Arc::new(Host::new(core.clone(), Vec::new));
    let runner = tokio::spawn(runtime.run());
    let executor = core.native_graphql().unwrap();
    let response=executor.execute(format!(r#"mutation {{ addAudioToQueue(query:"ids:{id}") selectAudio(mediaId:"{id}") {{ mediaId path }} }}"#).into()).await;
    assert!(response.errors.is_empty(), "{:?}", response.errors);
    assert_eq!(
        response.data.into_json().unwrap()["selectAudio"]["mediaId"],
        id
    );
    let response=executor.execute("{ audioQueueItemCount(query:\"\") audioQueueItems(query:\"\",offset:0,limit:200) { mediaId } audioPlayback { mediaId path } }".into()).await;
    assert!(response.errors.is_empty(), "{:?}", response.errors);
    let page = response.data.into_json().unwrap();
    assert_eq!(page["audioQueueItemCount"], 1);
    assert_eq!(page["audioQueueItems"][0]["mediaId"], id);
    assert_eq!(page["audioPlayback"]["mediaId"], id);
    let response = executor
        .execute(format!(r#"mutation {{ removeAudioFromQueue(mediaId:"{id}") }}"#).into())
        .await;
    assert!(response.errors.is_empty(), "{:?}", response.errors);
    let response = executor
        .execute(
            format!(
                r#"mutation {{ selectAudioByPath(path:{}) {{ mediaId path }} }}"#,
                plain_libs::serde_json::to_string(&raw.to_string_lossy()).unwrap()
            )
            .into(),
        )
        .await;
    assert!(response.errors.is_empty(), "{:?}", response.errors);
    let selected = response.data.into_json().unwrap();
    assert!(selected["selectAudioByPath"]["mediaId"].is_null());
    assert_eq!(
        selected["selectAudioByPath"]["path"],
        raw.to_string_lossy().as_ref()
    );
    let response = executor
        .execute("{ audioPlayback {mediaId path} }".into())
        .await;
    assert!(response.errors.is_empty(), "{:?}", response.errors);
    let result = response.data.into_json().unwrap();
    assert!(result["audioPlayback"]["mediaId"].is_null());
    assert_eq!(
        result["audioPlayback"]["path"],
        raw.to_string_lossy().as_ref()
    );
    assert_eq!(
        db.media_file_count(plain_rs::features::enums::DataType::Audio)
            .unwrap(),
        1
    );
    assert_eq!(
        plain_rs::features::media::audio::queue::queue_total(&db).unwrap(),
        0
    );
    let response = executor
        .execute("mutation { clearAudioQueue }".into())
        .await;
    assert!(response.errors.is_empty(), "{:?}", response.errors);
    assert_eq!(
        plain_rs::features::media::audio::queue::get_audio_current(&db).unwrap(),
        ""
    );
    core.stop_core().await;
    runner.await.unwrap().unwrap();
}

#[tokio::test]
async fn headless_download_refresh_accepts_the_current_callback_only() {
    let directory = Directory::new();
    let core = Arc::new(ContentServer::open(&directory.0).unwrap());
    let host = Host::new(core.clone(), Vec::new);
    assert_eq!(
        host.dispatch("downloadsRefresh", plain_libs::serde_json::json!({}))
            .await
            .unwrap(),
        Value::Null
    );
    assert!(
        host.dispatch("sharedFolderDownloadsRefresh", Value::Null)
            .await
            .is_err()
    );
    core.stop_core().await;
}
