use super::*;

#[tokio::test]
async fn photo_resource_uris_use_the_sdk_resource_stream_instead_of_filesystem_reads() {
    let directory = plain_libs::temporary::tempdir().unwrap();
    let core = crate::test_runtime::Core::open(directory.path()).unwrap();
    let state = core.runtime_state();
    let path = "ph://asset/L0/001";
    links::authorize_path(&state, path).unwrap();
    let result = read(
        &state,
        links::File {
            path: path.into(),
            media_id: "photos:asset/L0/001".into(),
            name: "photo.png".into(),
        },
        Options {
            access_order: 0,
            action: Action::Download,
            size: None,
            #[cfg(not(any(target_os = "android", target_os = "ios")))]
            starts_view: false,
        },
    )
    .await
    .unwrap();
    assert!(
        matches!(result, Content::Resource { path: resource, download: true, name: Some(name) } if resource == path && name == "photo.png")
    );
    core.stop_core().await;
}

#[tokio::test]
async fn managed_audio_thumbnail_returns_only_embedded_cover_bytes() {
    use crate::infrastructure::host::resource_stream::NativeResourceFile;

    let directory = plain_libs::temporary::tempdir().unwrap();
    let core = crate::test_runtime::Core::open(directory.path()).unwrap();
    let state = core.runtime_state();
    let (generation, mut requests) = state.host.connect();
    let path = "content://media/external/audio/media/42";
    for fixture in ["audio-cover.mp3", "audio-untagged.mp3"] {
        let host_state = state.clone();
        let result = tokio::spawn(async move {
            read(
                &host_state,
                links::File {
                    path: path.into(),
                    media_id: String::new(),
                    name: "song.mp3".into(),
                },
                Options {
                    access_order: 0,
                    action: Action::Preview,
                    size: Some(Size::Large),
                    #[cfg(not(any(target_os = "android", target_os = "ios")))]
                    starts_view: false,
                },
            )
            .await
            .unwrap()
        });
        let request = requests.recv().await.unwrap();
        assert_eq!(request["method"], "systemFileResource");
        assert_eq!(request["params"]["operation"], "mime");
        state
            .host
            .reply(
                generation,
                json!({"id":request["id"],"result":"audio/mpeg"}),
            )
            .unwrap();
        let request = requests.recv().await.unwrap();
        assert_eq!(request["method"], "fileResourceStream");
        let stream = state
            .resources
            .attach_native(request["params"]["id"].as_str().unwrap(), generation)
            .unwrap();
        state
            .host
            .reply(generation, json!({"id":request["id"],"result":null}))
            .unwrap();
        let metadata: plain_libs::serde_json::Value =
            plain_libs::serde_json::from_str(&stream.next_request().await.unwrap().unwrap())
                .unwrap();
        assert_eq!(metadata, json!({"path":path,"file":true}));
        let file = std::fs::File::open(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("testdata")
                .join(fixture),
        )
        .unwrap();
        stream
            .file(NativeResourceFile::new(file, 0, -1).unwrap())
            .await
            .unwrap();
        match result.await.unwrap() {
            Content::Thumbnail {
                bytes: Ok(Some(bytes)),
                ..
            } if fixture == "audio-cover.mp3" => assert_eq!(
                bytes.as_ref(),
                include_bytes!("../../../../../../plain-rs/testdata/v-prog-gray.jpg")
            ),
            Content::NotFound if fixture == "audio-untagged.mp3" => {}
            _ => panic!("unexpected audio preview for {fixture}"),
        }
    }
    core.stop_core().await;
}

#[tokio::test]
async fn photo_preview_uses_native_thumbnail_and_download_keeps_original() {
    check_native_photo_preview(Size::Small, 256).await;
}

#[tokio::test]
async fn large_photo_preview_requests_a_1024_pixel_native_thumbnail() {
    check_native_photo_preview(Size::Large, 1024).await;
}

async fn check_native_photo_preview(size: Size, edge: u32) {
    let directory = plain_libs::temporary::tempdir().unwrap();
    let core = crate::test_runtime::Core::open(directory.path()).unwrap();
    let state = core.runtime_state();
    let (generation, mut requests) = state.host.connect();
    let path = "ph://asset/L0/001";
    let file = || links::File {
        path: path.into(),
        media_id: "photos:asset/L0/001".into(),
        name: "photo.jpg".into(),
    };
    let options = |action, size| Options {
        access_order: 0,
        action,
        size,
        #[cfg(not(any(target_os = "android", target_os = "ios")))]
        starts_view: false,
    };
    let owned = state.clone();
    let mut preview = tokio::spawn(async move {
        read(&owned, file(), options(Action::Preview, Some(size))).await.unwrap()
    });
    let request = tokio::select! {
        request = requests.recv() => request.expect("native thumbnail request"),
        _ = &mut preview => panic!("preview finished without a native thumbnail request"),
        () = tokio::time::sleep(std::time::Duration::from_secs(5)) => panic!("no thumbnail request within deadline"),
    };
    assert_eq!(request["method"], "thumbnailDecode");
    assert_eq!(request["params"]["path"], path);
    assert_eq!(request["params"]["width"], edge);
    assert_eq!(request["params"]["height"], edge);
    // A synthetic host result makes it possible to distinguish thumbnail
    // delivery from the original resource stream without PhotoKit on macOS.
    let bytes = b"synthetic thumbnail".to_vec();
    state.thumbnails.submit(request["params"]["outputToken"].as_str().unwrap(), bytes.clone()).unwrap();
    state.host.reply(generation, json!({"id":request["id"],"result":true})).unwrap();
    assert!(matches!(preview.await.unwrap(), Content::Thumbnail { bytes: Ok(Some(data)), .. } if data.as_ref() == bytes));
    assert!(matches!(
        read(&state, file(), options(Action::Download, Some(size))).await.unwrap(),
        Content::Resource { path: original, download: true, .. } if original == path
    ));
    if size == Size::Large {
        for name in ["animation.gif", "video.mp4"] {
            assert!(matches!(
                read(
                    &state,
                    links::File { name: name.into(), ..file() },
                    options(Action::Preview, Some(Size::Large)),
                ).await.unwrap(),
                Content::Resource { path: original, download: false, .. } if original == path
            ));
        }
    }
    core.stop_core().await;
}
