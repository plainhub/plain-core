use super::*;
use crate::native::resources::{MAX_RESOURCE_READ_BYTES, NativeResourceRegistry};
use plain_rs::infrastructure::{
    db::chat_store::{SaveMode, peers},
    host::request_scope::NativeRequestScope,
};

#[path = "../native/uploads/fixture.rs"]
mod fixture;
use fixture::Fixture;

#[tokio::test]
async fn native_peer_resources_use_pinned_head_and_exact_bounded_ranges_without_a_local_listener() {
    let fixture = Fixture::new().await;
    assert_eq!(fixture.local.port, 0);
    let path = fixture.root.path().join("resource.bin");
    let bytes: Vec<u8> = (0..MAX_RESOURCE_READ_BYTES * 4 + 17)
        .map(|index| (index % 251) as u8)
        .collect();
    std::fs::write(&path, &bytes).unwrap();
    let registry = NativeResourceRegistry::default();
    let scope = NativeRequestScope::default();
    let resources = fixture.local.native_resources().unwrap();
    let remote_id = fixture.remote.runtime_state().native_client_id().unwrap();
    let local_id = fixture.local.runtime_state().native_client_id().unwrap();
    assert_eq!(fixture.peer.id, remote_id);
    assert!(
        peers::get(&fixture.local.runtime_state().db, "remote")
            .unwrap()
            .is_none()
    );
    assert_eq!(
        fixture
            .remote
            .runtime_state()
            .db
            .session_get(&local_id)
            .unwrap()
            .unwrap()
            .client_id,
        local_id,
    );
    let unknown = resources
        .open_peer(&registry, &scope, "remote", path.to_str().unwrap(), None)
        .await;
    assert!(matches!(unknown, Err(error) if error == "Managed device unavailable"));
    let info = resources
        .open_peer(
            &registry,
            &scope,
            &fixture.peer.id,
            path.to_str().unwrap(),
            None,
        )
        .await
        .unwrap();
    assert_eq!(info.size, bytes.len() as u64);
    assert_eq!(info.mime, "application/octet-stream");
    let resource = registry.get(&scope, &info.id).unwrap();
    for (offset, length) in [
        (0, 0),
        (7, MAX_RESOURCE_READ_BYTES * 2 + 3),
        (bytes.len() - 1, 1),
    ] {
        assert_eq!(
            resource
                .read_range(offset as u64, length as u64)
                .await
                .unwrap(),
            &bytes[offset..offset + length]
        );
    }
    assert!(
        resource
            .read_range(0, MAX_RESOURCE_RESPONSE_BYTES + 1)
            .await
            .is_err()
    );
    assert!(resource.read_range(bytes.len() as u64, 1).await.is_err());
    assert!(
        registry
            .get(&NativeRequestScope::default(), &info.id)
            .is_err()
    );
    registry.close_owner(scope.id());
    assert!(resource.read_range(0, 1).await.is_err());
    fixture.stop().await;
}

#[tokio::test]
async fn native_peer_resources_reject_permission_loss_and_paired_identity_revocation() {
    let fixture = Fixture::new().await;
    let path = fixture.root.path().join("resource.bin");
    std::fs::write(&path, b"bytes").unwrap();
    let registry = NativeResourceRegistry::default();
    let scope = NativeRequestScope::default();
    let resources = fixture.local.native_resources().unwrap();
    let info = resources
        .open_peer(
            &registry,
            &scope,
            &fixture.peer.id,
            path.to_str().unwrap(),
            None,
        )
        .await
        .unwrap();
    let resource = registry.get(&scope, &info.id).unwrap();
    fixture
        .remote
        .runtime_state()
        .prefs
        .set("remote_access", false)
        .unwrap();
    assert!(resource.read_range(0, 5).await.is_err());
    fixture
        .remote
        .runtime_state()
        .prefs
        .set("remote_access", true)
        .unwrap();
    assert_eq!(resource.read_range(0, 5).await.unwrap(), b"bytes");
    let mut peer = fixture.peer.clone();
    peer.public_key = plain_libs::utils::base64::base64_encode(&[99; 32]);
    peers::save(&fixture.local.runtime_state().db, &[peer], SaveMode::Upsert).unwrap();
    assert!(resource.read_range(0, 5).await.is_err());
    assert!(resource.read_range(0, 0).await.is_err());
    fixture.stop().await;
}

#[tokio::test]
async fn native_peer_resources_reject_changed_file_length_without_exposing_partial_bytes() {
    let fixture = Fixture::new().await;
    let path = fixture.root.path().join("resource.bin");
    std::fs::write(&path, b"initial").unwrap();
    let registry = NativeResourceRegistry::default();
    let scope = NativeRequestScope::default();
    let info = fixture
        .local
        .native_resources()
        .unwrap()
        .open_peer(
            &registry,
            &scope,
            &fixture.peer.id,
            path.to_str().unwrap(),
            None,
        )
        .await
        .unwrap();
    std::fs::write(&path, b"replaced-content").unwrap();
    assert!(
        registry
            .get(&scope, &info.id)
            .unwrap()
            .read_range(0, info.size)
            .await
            .is_err()
    );
    fixture.stop().await;
}

#[tokio::test]
async fn peer_exports_stream_large_files_to_local_collision_safe_destinations() {
    use crate::native::resources::ResourceDestination;
    use sha2::{Digest, Sha256};
    use std::io::{Read, Write};
    let fixture = Fixture::new().await;
    let source = fixture.root.path().join("large-source.bin");
    let chunk: Vec<u8> = (0..65536).map(|index| ((index * 17) % 251) as u8).collect();
    let mut file = std::fs::File::create(&source).unwrap();
    for _ in 0..513 {
        file.write_all(&chunk).unwrap();
    }
    drop(file);
    let destination = fixture.root.path().join("downloads");
    std::fs::create_dir(&destination).unwrap();
    let occupied = destination.join("large.bin");
    std::fs::write(&occupied, b"existing file").unwrap();
    let scope = NativeRequestScope::default();
    let mut samples = Vec::new();
    let path = fixture
        .local
        .native_resources()
        .unwrap()
        .export(
            &scope,
            Some(fixture.peer.id.as_str()),
            source.to_str().unwrap(),
            ResourceDestination::Directory {
                directory: destination.to_string_lossy().into_owned(),
                name: "large.bin".into(),
            },
            |bytes, total| samples.push((bytes, total)),
        )
        .await
        .unwrap();
    let length = std::fs::metadata(&source).unwrap().len();
    assert_eq!(samples.first(), Some(&(0, length)));
    assert_eq!(samples.last(), Some(&(length, length)));
    assert!(samples.windows(2).all(|pair| pair[0].0 < pair[1].0));
    assert_ne!(std::path::Path::new(&path), occupied);
    assert_eq!(std::fs::read(&occupied).unwrap(), b"existing file");
    assert!(std::fs::metadata(&path).unwrap().len() > MAX_RESOURCE_RESPONSE_BYTES);
    let digest = |path: &std::path::Path| {
        let mut file = std::fs::File::open(path).unwrap();
        let mut digest = Sha256::new();
        let mut buffer = [0; 65536];
        loop {
            let count = file.read(&mut buffer).unwrap();
            if count == 0 {
                break;
            }
            digest.update(&buffer[..count]);
        }
        digest.finalize()
    };
    assert_eq!(digest(&source), digest(std::path::Path::new(&path)));
    assert_eq!(std::fs::read_dir(&destination).unwrap().count(), 2);
    scope.close();
    assert!(
        fixture
            .local
            .native_resources()
            .unwrap()
            .export(
                &scope,
                Some(fixture.peer.id.as_str()),
                source.to_str().unwrap(),
                ResourceDestination::File(destination.join("canceled.bin")),
                |_, _| {},
            )
            .await
            .is_err()
    );
    assert_eq!(std::fs::read_dir(&destination).unwrap().count(), 2);
    fixture.stop().await;
}

#[tokio::test]
async fn peer_resources_reject_a_wrong_tls_pin_without_switching_transport() {
    let fixture = Fixture::new().await;
    let state = fixture.local.runtime_state();
    let route = state
        .managed_resources
        .route(&state, &fixture.peer.id)
        .await
        .unwrap();
    let bad = Arc::new(PeerRoute {
        peer: route.peer.clone(),
        base: route.base.clone(),
        client_id: route.client_id.clone(),
        key: route.key.clone(),
        url_key: route.url_key.clone(),
        pin: [0; 32],
        client: http_client::builder()
            .no_proxy()
            .https_only(true)
            .pin_certificate([0; 32])
            .redirect(http_client::redirect::Policy::none())
            .build()
            .unwrap(),
        expires: route.expires,
    });
    let slot = state
        .managed_resources
        .routes
        .lock()
        .unwrap()
        .get(&fixture.peer.id)
        .unwrap()
        .clone();
    *slot.lock().await = Some(bad);
    let path = fixture.root.path().join("resource.bin");
    std::fs::write(&path, b"bytes").unwrap();
    assert!(
        PeerResource::open(state, &fixture.peer.id, path.to_str().unwrap(), None)
            .await
            .is_err()
    );
    fixture.stop().await;
}

#[tokio::test]
async fn peer_generated_thumbnails_preserve_seekable_bytes_when_http_uses_a_full_body() {
    let fixture = Fixture::new().await;
    let path = fixture.root.path().join("image.png");
    plain_libs::image::RgbImage::from_fn(800, 600, |x, y| {
        plain_libs::image::Rgb([(x % 251) as u8, (y % 251) as u8, 20])
    })
    .save(&path)
    .unwrap();
    let registry = NativeResourceRegistry::default();
    let scope = NativeRequestScope::default();
    let info = fixture
        .local
        .native_resources()
        .unwrap()
        .open_peer(
            &registry,
            &scope,
            &fixture.peer.id,
            path.to_str().unwrap(),
            Some(Size::Small),
        )
        .await
        .unwrap();
    let resource = registry.get(&scope, &info.id).unwrap();
    let bytes = resource.read_range(0, info.size).await.unwrap();
    assert_eq!(resource.read_range(3, 11).await.unwrap(), bytes[3..14]);
    let decoded = plain_libs::image::load_from_memory(&bytes).unwrap();
    assert_eq!((decoded.width(), decoded.height()), (341, 256));
    let prepared = fixture
        .local
        .runtime_state()
        .cache
        .root()
        .join("native_resources");
    assert_eq!(std::fs::read_dir(&prepared).unwrap().count(), 1);
    registry.close_owner(scope.id());
    assert_eq!(std::fs::read_dir(&prepared).unwrap().count(), 0);
    assert!(resource.read_range(0, 1).await.is_err());
    fixture.stop().await;
}

async fn resource_download(fixture: &Fixture, url: &str, target: &std::path::Path) -> String {
    let response = fixture.local.native_graphql().unwrap().execute(plain_graphql::Request::new("mutation($input:DownloadInput!){createDownload(input:$input){id}}").variables(plain_graphql::Variables::from_json(plain_libs::serde_json::json!({"input":{"resources":{"urls":[url],"targetDir":target.to_str().unwrap()}}})))).await;
    assert!(response.errors.is_empty(), "{:?}", response.errors);
    response.data.into_json().unwrap()["createDownload"]["id"]
        .as_str()
        .unwrap()
        .into()
}

async fn terminal_download(fixture: &Fixture, id: &str) -> plain_rs::features::downloads::Download {
    let state = fixture.local.runtime_state();
    let mut changed = state.downloads.changed.subscribe();
    tokio::time::timeout(std::time::Duration::from_secs(5), async {
        loop {
            let task = state
                .downloads
                .snapshot()
                .into_iter()
                .find(|task| task.id == id)
                .unwrap();
            if task.status.terminal() {
                return task;
            }
            changed.changed().await.unwrap();
        }
    })
    .await
    .unwrap()
}

#[tokio::test]
async fn generic_downloads_use_remote_file_urls_and_preserve_pinning_and_management_revocation() {
    use plain_rs::features::downloads::Status;
    let fixture = Fixture::new().await;
    let directory = fixture.root.path().join("source");
    std::fs::create_dir(&directory).unwrap();
    let bytes: Vec<u8> = (0..128 * 1024).map(|index| (index % 251) as u8).collect();
    std::fs::write(directory.join("source.bin"), &bytes).unwrap();
    let response = fixture.local.native_graphql().unwrap().execute_peer_scoped(&fixture.peer.id, plain_graphql::Request::new("query($root:String!){files(root:$root,query:\"\",offset:0,limit:10,sortBy:NAME_ASC){name path}}").variables(plain_graphql::Variables::from_json(plain_libs::serde_json::json!({"root":directory.to_str().unwrap()}))), Default::default(), std::time::Duration::from_secs(30)).await.unwrap();
    assert!(response.errors.is_empty(), "{:?}", response.errors);
    let data = response.data.into_json().unwrap();
    let reference = data["files"][0]["path"].as_str().unwrap();
    let state = fixture.local.runtime_state();
    let route = state
        .managed_resources
        .route(&state, &fixture.peer.id)
        .await
        .unwrap();
    let id = plain_rs::features::files::resource_link::seal(
        &plain_rs::features::files::resource_link::Scope::Session(route.client_id.clone()),
        &route.url_key,
        &plain_rs::features::files::resource_link::Resource::reference(reference),
    ).unwrap();
    let url = route.base.join(&plain_rs::features::services::files::links::download_url(&id)).unwrap().to_string();
    let target = fixture.root.path().join("saved");
    let id = resource_download(&fixture, &url, &target).await;
    let completed = terminal_download(&fixture, &id).await;
    assert_eq!(completed.status, Status::Completed, "{}", completed.error);
    assert_eq!(completed.downloaded_bytes, bytes.len() as i64);
    assert_eq!(std::fs::read(target.join("source.bin")).unwrap(), bytes);
    let slot = state
        .managed_resources
        .routes
        .lock()
        .unwrap()
        .get(&fixture.peer.id)
        .unwrap()
        .clone();
    let wrong = Arc::new(PeerRoute {
        peer: route.peer.clone(),
        base: route.base.clone(),
        client_id: route.client_id.clone(),
        key: route.key.clone(),
        url_key: route.url_key.clone(),
        pin: [0; 32],
        client: http_client::builder()
            .no_proxy()
            .https_only(true)
            .pin_certificate([0; 32])
            .redirect(http_client::redirect::Policy::none())
            .build()
            .unwrap(),
        expires: route.expires,
    });
    *slot.lock().await = Some(wrong);
    let denied = fixture.root.path().join("wrong-pin");
    let id = resource_download(&fixture, &url, &denied).await;
    assert_eq!(
        terminal_download(&fixture, &id).await.status,
        Status::Failed
    );
    assert!(!denied.exists());
    *slot.lock().await = Some(route);
    let local_id = fixture.local.runtime_state().native_client_id().unwrap();
    assert_eq!(
        fixture
            .remote
            .runtime_state()
            .db
            .session_delete(&local_id)
            .unwrap(),
        1,
    );
    let revoked = fixture.root.path().join("revoked");
    let id = resource_download(&fixture, &url, &revoked).await;
    assert_eq!(
        terminal_download(&fixture, &id).await.status,
        Status::Failed
    );
    assert!(!revoked.exists());
    assert_eq!(std::fs::read(target.join("source.bin")).unwrap(), bytes);
    fixture.stop().await;
}

#[tokio::test]
async fn native_archive_batch_reports_real_zip_bytes_for_local_and_paired_sources() {
    use crate::native::resources::{DownloadEvent, DownloadFile};
    use plain_libs::serde_json::{from_value, json};
    use std::io::Read;
    let fixture = Fixture::new().await;
    let input = fixture.root.path().join("videos");
    std::fs::create_dir(&input).unwrap();
    let path = input.join("clip.mp4");
    std::fs::write(&path, b"generated clip").unwrap();
    let output = fixture.root.path().join("downloads");
    let resources = fixture.local.native_resources().unwrap();
    for (state, peer) in [
        (fixture.local.runtime_state(), None),
        (
            fixture.remote.runtime_state(),
            Some(fixture.peer.id.as_str()),
        ),
    ] {
        let rows = state
            .db
            .record_media_files(&[plain_rs::infrastructure::db::MediaFileMetadata {
                data_type: plain_rs::features::enums::DataType::Video,
                path: path.to_string_lossy().into_owned(),
                title: "clip".into(),
                artist: String::new(),
                album: String::new(),
                album_artist: String::new(),
                bucket_id: "videos".into(),
                size_bytes: 14,
                duration_ms: 1000,
                width: 320,
                height: 240,
                rotation: 0,
                taken_at: None,
                created_at: "2026-01-01T00:00:00.000Z".into(),
                updated_at: "2026-01-01T00:00:00.000Z".into(),
            }])
            .unwrap();
        state
            .temp_values
            .set("selection".into(), json!([{"path":path}]).to_string());
        for request in [
            json!({"name":"videos.zip", "archive":{"type":"FILE", "id":"selection"}}),
            json!({"name":"videos.zip", "directory":input}),
            json!({"name":"videos.zip", "archive":{"type":"VIDEO", "query":format!("ids:{}",rows[0].id)}}),
        ] {
            let events = std::sync::Mutex::new(Vec::new());
            resources
                .export_batch(
                    &NativeRequestScope::default(),
                    peer,
                    output.to_str().unwrap(),
                    vec![from_value::<DownloadFile>(request).unwrap()],
                    &Default::default(),
                    |event| events.lock().unwrap().push(event),
                )
                .await;
            let events = events.into_inner().unwrap();
            let Some(DownloadEvent::Saved { path, .. }) = events.last() else {
                panic!(
                    "archive failed: {}",
                    plain_libs::serde_json::to_string(&events).unwrap()
                );
            };
            let file = std::fs::File::open(path).unwrap();
            let length = file.metadata().unwrap().len();
            assert!(
                matches!(events.first(), Some(DownloadEvent::Progress { bytes:0, total, .. }) if *total == length)
            );
            assert!(
                matches!(&events[events.len()-2], DownloadEvent::Progress { bytes, total, .. } if *bytes == length && *total == length)
            );
            let mut archive = plain_libs::zip::ZipArchive::new(file).unwrap();
            let mut bytes = Vec::new();
            archive
                .by_name("clip.mp4")
                .unwrap()
                .read_to_end(&mut bytes)
                .unwrap();
            assert_eq!(bytes, b"generated clip");
        }
    }
    assert_eq!(std::fs::read_dir(output).unwrap().count(), 6);
    fixture.stop().await;
}
