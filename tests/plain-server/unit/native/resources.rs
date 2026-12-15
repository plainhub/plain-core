use super::*;
use crate::server::ContentServer;

#[tokio::test]
async fn native_references_share_http_path_authorization_without_a_listener() {
    let root = plain_libs::temporary::tempdir().unwrap();
    let core = ContentServer::open(root.path()).unwrap();
    let registry = NativeResourceRegistry::default();
    let scope = NativeRequestScope::default();
    let files = plain_libs::temporary::tempdir().unwrap();
    let path = files.path().join("fixture.bin");
    std::fs::write(&path, b"0123456789").unwrap();
    let resources = core.native_resources().unwrap();
    let info = resources
        .open(&registry, &scope, path.to_str().unwrap(), None)
        .await
        .unwrap();
    assert_eq!(
        registry
            .get(&scope, &info.id)
            .unwrap()
            .read_range(2, 5)
            .await
            .unwrap(),
        b"23456"
    );
    let private = root.path().join("private.txt");
    std::fs::write(&private, b"private fixture").unwrap();
    assert!(
        resources
            .open(&registry, &scope, private.to_str().unwrap(), None)
            .await
            .is_err()
    );
    let opened = registry.get(&scope, &info.id).unwrap();
    core.stop_core().await;
    assert!(opened.read_range(0, 1).await.is_err());
    assert!(registry.get(&scope, &info.id).is_err());
    assert!(
        resources
            .open(&registry, &scope, path.to_str().unwrap(), None)
            .await
            .is_err()
    );
}

#[tokio::test]
async fn thumbnails_use_shared_content_output_and_not_original_file_bytes() {
    let root = plain_libs::temporary::tempdir().unwrap();
    let core = ContentServer::open(root.path()).unwrap();
    let registry = NativeResourceRegistry::default();
    let scope = NativeRequestScope::default();
    let files = plain_libs::temporary::tempdir().unwrap();
    let library = files.path().join("Fixture.imovielibrary");
    std::fs::create_dir(&library).unwrap();
    let path = library.join("fixture.png");
    plain_libs::image::RgbImage::from_fn(1600, 1200, |x, y| {
        plain_libs::image::Rgb([(x % 251) as u8, (y % 251) as u8, 97])
    })
    .save(&path)
    .unwrap();
    let resources = core.native_resources().unwrap();
    let original = resources
        .open(&registry, &scope, path.to_str().unwrap(), None)
        .await
        .unwrap();
    let thumbnail = resources
        .open(&registry, &scope, path.to_str().unwrap(), Some(Size::Small))
        .await
        .unwrap();
    assert_ne!(original.id, thumbnail.id);
    assert!(thumbnail.size < original.size);
    assert_eq!(original.mime, "image/png");
    let bytes = registry
        .get(&scope, &thumbnail.id)
        .unwrap()
        .read_range(0, thumbnail.size)
        .await
        .unwrap();
    assert_eq!(thumbnail.mime, content::thumbnail_mime(&bytes));
    let image = plain_libs::image::load_from_memory(&bytes).unwrap();
    assert_eq!((image.width(), image.height()), (341, 256));
    let prepared = core.runtime_state().cache.root().join("native_resources");
    assert_eq!(std::fs::read_dir(&prepared).unwrap().count(), 1);
    registry.close_owner(scope.id());
    assert_eq!(std::fs::read_dir(&prepared).unwrap().count(), 0);
    scope.close();
    assert!(registry.get(&scope, &thumbnail.id).is_err());
    core.stop_core().await;
}

#[test]
fn active_document_mime_types_never_receive_inline_native_resources() {
    for mime in [
        "text/html",
        "Text/HTML; charset=utf-8",
        "image/svg+xml",
        " IMAGE/SVG+XML ; charset=UTF-8",
        "application/xhtml+xml",
        "text/xml",
        "application/xml",
    ] {
        assert!(!inline_allowed(mime), "{mime}");
    }
    for mime in [
        "image/png",
        "image/webp",
        "video/mp4",
        "text/plain; charset=utf-8",
        "application/octet-stream",
    ] {
        assert!(inline_allowed(mime), "{mime}");
    }
}

#[tokio::test]
async fn native_export_replaces_only_the_selected_local_destination() {
    let root = plain_libs::temporary::tempdir().unwrap();
    let core = ContentServer::open(root.path()).unwrap();
    let files = plain_libs::temporary::tempdir().unwrap();
    let source = files.path().join("source.bin");
    let destination = files.path().join("output.bin");
    std::fs::write(&source, b"original fixture").unwrap();
    std::fs::write(&destination, b"old destination").unwrap();
    let path = core
        .native_resources()
        .unwrap()
        .export(
            &NativeRequestScope::default(),
            None,
            source.to_str().unwrap(),
            ResourceDestination::File(destination.clone()),
            |_, _| {},
        )
        .await
        .unwrap();
    assert_eq!(std::path::Path::new(&path), destination);
    assert_eq!(std::fs::read(&destination).unwrap(), b"original fixture");
    assert_eq!(std::fs::read(&source).unwrap(), b"original fixture");
    assert_eq!(std::fs::read_dir(files.path()).unwrap().count(), 2);
    core.stop_core().await;
}

#[tokio::test]
async fn native_archive_entries_use_the_existing_content_materializer_for_preview_and_export() {
    use std::io::Write;
    let root = plain_libs::temporary::tempdir().unwrap();
    let core = ContentServer::open(root.path()).unwrap();
    let files = plain_libs::temporary::tempdir().unwrap();
    let archive = files.path().join("fixture.zip");
    let mut zip = plain_libs::zip::ZipWriter::new(std::fs::File::create(&archive).unwrap());
    zip.start_file("folder/file.txt", plain_libs::zip::write::SimpleFileOptions::default())
        .unwrap();
    zip.write_all(b"archive fixture").unwrap();
    zip.finish().unwrap();
    let reference = format!("{}!zip!/folder/file.txt", archive.display());
    let registry = NativeResourceRegistry::default();
    let scope = NativeRequestScope::default();
    let resources = core.native_resources().unwrap();
    let info = resources
        .open(&registry, &scope, &reference, None)
        .await
        .unwrap();
    assert_eq!(info.name, "file.txt");
    assert_eq!(
        registry
            .get(&scope, &info.id)
            .unwrap()
            .read_range(0, info.size)
            .await
            .unwrap(),
        b"archive fixture"
    );
    let destination = files.path().join("export.txt");
    resources
        .export(
            &scope,
            None,
            &reference,
            ResourceDestination::File(destination.clone()),
            |_, _| {},
        )
        .await
        .unwrap();
    assert_eq!(std::fs::read(destination).unwrap(), b"archive fixture");
    core.stop_core().await;
}

#[tokio::test]
async fn native_export_to_the_same_inode_does_not_replace_its_identity() {
    let root = plain_libs::temporary::tempdir().unwrap();
    let core = ContentServer::open(root.path()).unwrap();
    let files = plain_libs::temporary::tempdir().unwrap();
    let source = files.path().join("source.bin");
    let alias = files.path().join("alias.bin");
    std::fs::write(&source, b"original fixture").unwrap();
    std::fs::hard_link(&source, &alias).unwrap();
    core.native_resources()
        .unwrap()
        .export(
            &NativeRequestScope::default(),
            None,
            source.to_str().unwrap(),
            ResourceDestination::File(alias.clone()),
            |_, _| {},
        )
        .await
        .unwrap();
    assert!(plain_libs::utils::file_identity::same(&source, &alias).unwrap());
    assert_eq!(std::fs::read_dir(files.path()).unwrap().count(), 2);
    core.stop_core().await;
}

#[tokio::test]
async fn resource_preparation_is_bounded_before_metadata_or_thumbnail_work() {
    use std::{future::Future, task::Poll};
    let root = plain_libs::temporary::tempdir().unwrap();
    let core = ContentServer::open(root.path()).unwrap();
    let registry = NativeResourceRegistry::default();
    let scope = NativeRequestScope::default();
    let mut permits = Vec::new();
    for _ in 0..4 {
        permits.push(registry.prepare().await.unwrap());
    }
    let resources = core.native_resources().unwrap();
    let mut open =
        Box::pin(resources.open(&registry, &scope, "/missing-fixture", Some(Size::Small)));
    assert!(std::future::poll_fn(|cx| Poll::Ready(open.as_mut().poll(cx).is_pending())).await);
    scope.close();
    assert!(open.await.is_err());
    drop(permits);
    core.stop_core().await;
}

#[tokio::test]
async fn queued_exports_wait_before_contacting_the_peer() {
    let root = plain_libs::temporary::tempdir().unwrap();
    let core = ContentServer::open(root.path()).unwrap();
    let files = plain_libs::temporary::tempdir().unwrap();
    let resources = core.native_resources().unwrap();
    let scope = NativeRequestScope::default();
    let mut occupied = Vec::new();
    for _ in 0..4 {
        occupied.push(resources.state.remote_cache.reserve().await.unwrap());
    }
    let mut export = Box::pin(resources.export(
        &scope,
        Some("missing-peer"),
        "/fixture.bin",
        ResourceDestination::File(files.path().join("out.bin")),
        |_, _| {},
    ));
    tokio::select! {
        biased;
        result = &mut export => panic!("peer resolved before admission: {result:?}"),
        _ = tokio::time::sleep(std::time::Duration::from_millis(100)) => {}
    }
    scope.close();
    assert_eq!(export.await.unwrap_err(), "resource owner closed");
    drop(occupied);
    core.stop_core().await;
}

#[tokio::test]
async fn batch_downloads_finish_each_file_once_and_continue_after_a_failure() {
    let root = plain_libs::temporary::tempdir().unwrap();
    let core = ContentServer::open(root.path()).unwrap();
    let files = plain_libs::temporary::tempdir().unwrap();
    let source = files.path().join("source.bin");
    std::fs::write(&source, b"fixture").unwrap();
    let events = Mutex::new(Vec::new());
    let batch = (0..200).map(|index| DownloadFile {
        source: DownloadSource::Path(source.to_string_lossy().into_owned()),
        name: if index == 7 { "../invalid".into() } else { format!("{index}.bin") },
    }).collect();
    core.native_resources().unwrap().export_batch(
        &NativeRequestScope::default(), None, files.path().to_str().unwrap(), batch, &Default::default(),
        |event| events.lock().unwrap().push(event),
    ).await;
    let mut active = std::collections::HashSet::new();
    let mut finished = std::collections::HashSet::new();
    for event in events.into_inner().unwrap() {
        match event {
            DownloadEvent::Ready { .. } => panic!("unexpected channel registration"),
            DownloadEvent::Progress { index, bytes, total } => {
                assert_eq!(total, 7);
                if bytes == 0 {
                    assert!(active.insert(index));
                    assert!(active.len() <= 4);
                }
            }
            DownloadEvent::Saved { index, path } => {
                assert!(active.remove(&index));
                assert!(finished.insert(index));
                assert_eq!(std::fs::read(path).unwrap(), b"fixture");
            }
            DownloadEvent::Failed { index, .. } => {
                assert_eq!(index, 7);
                assert!(finished.insert(index));
            }
        }
    }
    assert!(active.is_empty());
    assert_eq!(finished.len(), 200);
    core.stop_core().await;
}

#[tokio::test]
async fn batch_controls_gate_writes_resume_and_discard_canceled_files() {
    use plain_rs::features::services::files::remote_cache::{DownloadAction, DownloadControl};
    let root = plain_libs::temporary::tempdir().unwrap();
    let core = crate::server::ContentServer::open(&root.path().join("core")).unwrap();
    let source = root.path().join("source.bin");
    let directory = root.path().join("out");
    std::fs::create_dir(&directory).unwrap();
    std::fs::write(&source, b"generated bytes").unwrap();
    let scope = NativeRequestScope::default();
    let resources = core.native_resources().unwrap();
    for (name, action) in [("kept.bin", DownloadAction::Resume), ("canceled.bin", DownloadAction::Cancel)] {
        let control = DownloadControl::default();
        control.set(DownloadAction::Pause);
        let events = std::sync::Mutex::new(Vec::new());
        let mut task = std::pin::pin!(resources.export_batch(
            &scope, None, directory.to_str().unwrap(),
            vec![DownloadFile { source: DownloadSource::Path(source.to_string_lossy().into()), name: name.into() }],
            &control, |event| {
                if matches!(event, DownloadEvent::Progress { bytes, .. } if bytes > 0) {
                    control.set(DownloadAction::Pause);
                }
                events.lock().unwrap().push(event)
            },
        ));
        assert!(futures_util::poll!(&mut task).is_pending());
        assert!(events.lock().unwrap().is_empty());
        control.set(DownloadAction::Resume);
        tokio::select! {
            _ = &mut task => panic!("paused download finished"),
            _ = async { while events.lock().unwrap().len() < 2 { tokio::task::yield_now().await; } } => {}
        }
        assert!(futures_util::poll!(&mut task).is_pending());
        assert!(!directory.join(name).exists());
        assert_eq!(events.lock().unwrap().len(), 2);
        control.set(action);
        task.await;
    }
    assert_eq!(std::fs::read(directory.join("kept.bin")).unwrap(), b"generated bytes");
    assert_eq!(std::fs::read_dir(directory).unwrap().count(), 1);
    core.stop_core().await;
}
