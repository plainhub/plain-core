use super::*;
use plain_libs::serde_json::json;
use plain_rs::features::files::resource_link::{self, Resource, ResourceType, Scope};
use std::sync::{Arc, Mutex};

#[tokio::test]
async fn listed_system_media_thumbnails_skip_host_lookups_and_reuse_rust_decodes() {
    let root = plain_libs::temporary::tempdir().unwrap();
    let key = [42; 32];
    let core = ContentServer::start_with_config(
        &root.path().join("data"),
        &plain_libs::utils::base64::base64_encode(&key),
        Arc::new(plain_rs::features::prefs::Prefs::in_memory()),
        plain_rs::infrastructure::host::startup::StartupConfig {
            system_media_catalog: true,
            ..plain_rs::infrastructure::platform::startup::config()
        },
    )
    .unwrap();
    let state = core.runtime_state();
    state.file_platform.use_sdk_for_test();
    let photo = root.path().join("photo.png");
    plain_libs::image::RgbImage::from_pixel(640, 480, plain_libs::image::Rgb([40, 90, 150]))
        .save(&photo)
        .unwrap();
    let video = root.path().join("clip.mp4");
    std::fs::write(
        &video,
        include_bytes!("../../../../../plain-rs/testdata/video-h264-high.mp4"),
    )
    .unwrap();
    let row = |id: &str, path: &std::path::Path| {
        let meta = path.metadata().unwrap();
        let updated =
            plain_libs::chrono::DateTime::<plain_libs::chrono::Utc>::from(meta.modified().unwrap());
        json!({"id": id, "path":path, "size":meta.len(), "durationMs":1000, "updatedAt":updated.to_rfc3339()})
    };
    let image_row = row("17", &photo);
    let video_row = row("18", &video);
    let calls = Arc::new(Mutex::new(Vec::new()));
    let recorded = calls.clone();
    let host = state.host.clone();
    let (generation, mut requests) = host.connect();
    let provider = tokio::spawn(async move {
        while let Some(request) = requests.recv().await {
            let method = request["method"].as_str().unwrap();
            recorded.lock().unwrap().push(method.to_owned());
            let result = match method {
                "systemMediaRows" if request["params"]["dataType"] == "IMAGE" => json!([image_row]),
                "systemMediaRows" => json!([video_row]),
                "systemFileIndexRows" => {
                    let item = if request["params"]["plan"]["ids"][0] == "17" {
                        &image_row
                    } else {
                        &video_row
                    };
                    json!([{"mediaId":item["id"],"path":item["path"],"name":"fixture"}])
                }
                _ => json!(null),
            };
            host.reply(generation, json!({"id":request["id"],"result":result}))
                .unwrap();
        }
    });
    let scope = Scope::Session(state.native_client_id().unwrap());
    let query = |id: &str| {
        let id = resource_link::seal(
            &scope,
            &key,
            &Resource {
                r#type: ResourceType::Media,
                id: id.into(),
                name: None,
            },
        )
        .unwrap();
        format!("id={id}&size=SM&action=PREVIEW")
    };
    let previews = [query("17"), query("18")];
    for refresh in [false, true] {
        let page = core.graphql_executor().execute(plain_graphql::Request::new(
            r#"{ images(query:"",offset:0,limit:48,sortBy:NAME_ASC){id path} videos(query:"",offset:0,limit:48,sortBy:NAME_ASC){id path} }"#
        )).await;
        assert!(page.errors.is_empty(), "{:?}", page.errors);
        assert_eq!(
            calls.lock().unwrap().drain(..).collect::<Vec<_>>(),
            ["systemMediaRows", "systemMediaRows"]
        );
        let mut occupied = Vec::new();
        if refresh {
            for _ in 0..plain_rs::infrastructure::host::bridge::REQUEST_CAPACITY {
                occupied.push(state.host.reserve_callback().await.unwrap());
            }
        }
        for preview in &previews {
            let response = call_fs(&state, preview, &[]).await;
            let status = response.status();
            let bytes = body_bytes(response).await;
            assert_eq!(
                status,
                StatusCode::OK,
                "{}",
                String::from_utf8_lossy(&bytes)
            );
            plain_libs::image::load_from_memory(&bytes).unwrap();
        }
        assert_eq!(*calls.lock().unwrap(), Vec::<String>::new());
    }
    assert_eq!(
        state
            .thumbnails
            .native_decodes
            .load(std::sync::atomic::Ordering::Relaxed),
        2
    );
    let original = previews[0].replace("&size=SM", "");
    let response = call_fs(&state, &original, &[]).await;
    assert_eq!(body_bytes(response).await, std::fs::read(&photo).unwrap());
    assert_eq!(
        calls.lock().unwrap().drain(..).collect::<Vec<_>>(),
        ["systemFileIndexRows"]
    );

    let private = root.path().join("data/private.png");
    std::fs::copy(&photo, &private).unwrap();
    state
        .file_platform
        .remember_preview_paths(&[row("19", &private)]);
    assert_eq!(
        call_fs(&state, &query("19"), &[]).await.status(),
        StatusCode::FORBIDDEN
    );
    assert!(calls.lock().unwrap().is_empty());

    std::fs::rename(&photo, root.path().join("moved.png")).unwrap();
    let response = call_fs(&state, &previews[0], &[]).await;
    assert_eq!(response.status(), StatusCode::NOT_FOUND);
    assert_eq!(*calls.lock().unwrap(), ["systemFileIndexRows"]);
    core.stop_core().await;
    provider.abort();
}

#[tokio::test]
async fn system_only_video_decodes_once_then_uses_the_rust_cache() {
    let (_root, core, state, _) = test_state();
    state.file_platform.use_sdk_for_test();
    let files = plain_libs::temporary::tempdir().unwrap();
    let video = files.path().join("clip.webm");
    std::fs::write(&video, b"system decoder fixture").unwrap();
    let png = files.path().join("frame.png");
    plain_libs::image::RgbImage::from_pixel(96, 64, plain_libs::image::Rgb([40, 90, 150]))
        .save(&png)
        .unwrap();
    let id = file_id(&state, video.to_str().unwrap());
    let query = format!("id={id}&size=SM&action=PREVIEW");
    let host = state.host.clone();
    let (generation, mut requests) = host.connect();
    let thumbnails = state.thumbnails.clone();
    let decoder = tokio::spawn(async move {
        let request = requests.recv().await.unwrap();
        assert_eq!(request["method"], "thumbnailDecode");
        thumbnails
            .submit(
                request["params"]["outputToken"].as_str().unwrap(),
                std::fs::read(png).unwrap(),
            )
            .unwrap();
        host.reply(generation, json!({"id":request["id"],"result":true}))
            .unwrap();
        requests
    });
    let first = call_fs(&state, &query, &[]).await;
    assert_eq!(first.status(), StatusCode::OK);
    let mut requests = decoder.await.unwrap();
    let second = call_fs(&state, &query, &[]).await;
    assert_eq!(second.status(), StatusCode::OK);
    assert_eq!(body_bytes(first).await, body_bytes(second).await);
    assert!(requests.try_recv().is_err());
    core.stop_core().await;
}
