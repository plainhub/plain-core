use super::*;

#[tokio::test]
async fn watcher_recovery_and_paired_directory_rename_preserve_rebuild_progress() {
    let directory = directory_scan_fixture();
    let source = directory.path().join("source");
    let old = source.join("old");
    let new = source.join("new");
    std::fs::create_dir_all(&old).unwrap();
    std::fs::write(old.join("document.txt"), b"document").unwrap();
    let core = crate::test_runtime::Core::open(&directory.path().join("core")).unwrap();
    let state = core.runtime_state();
    let catalog = NativeMediaCatalog::new(state.clone());
    state
        .media_scans
        .set_defaults(crate::features::files::index_scope::Defaults::default())
        .unwrap();
    crate::features::services::files::indexing::set_directories(
        &catalog.state.db,
        &[source.to_string_lossy().into_owned()],
    )
    .unwrap();
    catalog.configure_scan_directories(None).unwrap();
    let before = catalog
        .scan_directory(source.to_str().unwrap())
        .await
        .unwrap();
    let file_id = catalog
        .path_identities(&old).await
        .unwrap()
        .pop()
        .unwrap()
        .file_id;
    let mut progress = state.events.subscribe();
    catalog
        .apply_watch_event(
            plain_libs::file_events::Event::new(plain_libs::file_events::EventKind::Other)
                .add_path(source.canonicalize().unwrap()),
        )
        .await
        .unwrap();
    std::fs::write(old.join("pending.txt"), b"pending").unwrap();
    std::fs::rename(&old, &new).unwrap();
    catalog
        .apply_watch_event(
            plain_libs::file_events::Event::new(plain_libs::file_events::EventKind::Modify(plain_libs::file_events::event::ModifyKind::Name(
                plain_libs::file_events::event::RenameMode::Both,
            )))
            .add_path(old.clone())
            .add_path(new.clone()),
        )
        .await
        .unwrap();
    let moved = catalog.path_identities(&new).await.unwrap();
    assert_eq!(moved.last().unwrap().file_id, file_id);
    assert!(!moved.iter().any(|row| row.path.ends_with("/pending.txt")));
    assert!(catalog.path_identities(&old).await.unwrap().is_empty());
    assert_eq!(
        plain_libs::serde_json::to_value(state.media_scans.snapshot().unwrap()).unwrap(),
        plain_libs::serde_json::to_value(Some(before)).unwrap()
    );
    while let Ok(event) = progress.try_recv() {
        assert_ne!(
            event.event_type,
            crate::infrastructure::events::MEDIA_SCAN_PROGRESS
        );
    }
    core.stop_core().await;
}

#[tokio::test]
async fn watcher_recovery_rescans_only_the_reported_root() {
    let directory = directory_scan_fixture();
    let roots = [
        directory.path().join("reported"),
        directory.path().join("unrelated"),
    ];
    let paths = roots.each_ref().map(|root| {
        std::fs::create_dir(root).unwrap();
        let path = root.join("generated.rs");
        std::fs::write(&path, b"generated fixture").unwrap();
        path.canonicalize().unwrap()
    });
    let core = crate::test_runtime::Core::open(&directory.path().join("core")).unwrap();
    let state = core.runtime_state();
    let catalog = NativeMediaCatalog::new(state.clone());
    state
        .media_scans
        .set_defaults(crate::features::files::index_scope::Defaults::default())
        .unwrap();
    let sources: Vec<_> = roots
        .iter()
        .map(|root| root.canonicalize().unwrap().to_str().unwrap().to_owned())
        .collect();
    crate::features::services::files::indexing::set_directories(&state.db, &sources).unwrap();
    catalog.configure_scan_directories(None).unwrap();
    catalog
        .scan_directories(sources.clone(), Purpose::Rebuild)
        .await
        .unwrap();

    let scan_id = |path: &std::path::Path| {
        state.db.with_conn(|conn| {
            conn.query_row(
                "SELECT f.last_seen_scan_id FROM files f JOIN file_catalog c ON c.file_id=f.id WHERE c.path=?1",
                [path.to_str().unwrap()],
                |row| row.get::<_, String>(0),
            )
        }).unwrap()
    };
    let before = paths.each_ref().map(|path| scan_id(path));
    std::fs::write(&paths[0], b"changed in reporting root").unwrap();
    std::fs::write(&paths[1], b"changed outside reporting root").unwrap();
    let event = plain_libs::file_events::Event::new(plain_libs::file_events::EventKind::Other)
        .add_path(std::path::PathBuf::from(&sources[0]));
    catalog.apply_watch_event(event).await.unwrap();

    assert_ne!(scan_id(&paths[0]), before[0], "the reporting root must be reconciled");
    assert_eq!(scan_id(&paths[1]), before[1], "another index root must not be rescanned");
    let indexed = scan_id(&paths[0]);
    std::fs::remove_dir_all(&roots[0]).unwrap();
    let event = plain_libs::file_events::Event::new(plain_libs::file_events::EventKind::Other)
        .add_path(roots[0].clone());
    assert!(catalog.apply_watch_event(event).await.is_err());
    assert_eq!(scan_id(&paths[0]), indexed);
    core.stop_core().await;
}

#[tokio::test]
async fn local_recovery_scans_only_the_affected_subtree() {
    let directory = directory_scan_fixture();
    let root = directory.path().join("source");
    let nested = root.join("nested");
    std::fs::create_dir_all(&nested).unwrap();
    let root = root.canonicalize().unwrap();
    let core = crate::test_runtime::Core::open(&directory.path().join("core")).unwrap();
    let state = core.runtime_state();
    let catalog = NativeMediaCatalog::new(state.clone());
    state.media_scans.set_defaults(crate::features::files::index_scope::Defaults::default()).unwrap();
    crate::features::services::files::indexing::set_directories(&state.db, &[root.to_str().unwrap().into()]).unwrap();
    catalog.configure_scan_directories(None).unwrap();
    std::fs::write(nested.join("inside.rs"), b"generated").unwrap();
    std::fs::write(root.join("outside.rs"), b"generated").unwrap();
    let event = plain_libs::file_events::Event::new(plain_libs::file_events::EventKind::Other)
        .add_path(nested.canonicalize().unwrap());
    catalog.apply_watch_event(event).await.unwrap();
    let names = state.db.with_conn(|conn| conn.prepare("SELECT file_name FROM files WHERE kind='FILE'").unwrap()
        .query_map([], |row| row.get::<_, String>(0)).unwrap().collect::<Result<Vec<_>, _>>().unwrap());
    assert_eq!(names, ["inside.rs"]);
    core.stop_core().await;
}

#[tokio::test]
async fn global_scan_walks_overlapping_roots_once() {
    let directory = directory_scan_fixture();
    let root = directory.path().join("source");
    let child = root.join("child");
    std::fs::create_dir_all(&child).unwrap();
    std::fs::write(child.join("inside.rs"), b"generated").unwrap();
    let core = crate::test_runtime::Core::open(&directory.path().join("core")).unwrap();
    let catalog = NativeMediaCatalog::new(core.runtime_state());
    let sources = [&child, &root, &child].map(|path| path.canonicalize().unwrap().to_str().unwrap().to_owned());
    let result = catalog.scan_directories(sources.into(), Purpose::Rebuild).await.unwrap();
    assert_eq!(catalog.directory_walks.load(std::sync::atomic::Ordering::Relaxed), 1);
    assert_eq!(result.processed_files, 1);
    assert_eq!(result.sources.len(), 2);
    assert!(result.sources.iter().all(|source| matches!(source.state, crate::features::services::files::media_scans::CoverageState::Completed)));
    core.stop_core().await;
}

#[tokio::test]
async fn repeated_global_scan_skips_unchanged_rows_and_media_reads() {
    let directory = directory_scan_fixture();
    let root = directory.path().join("source");
    std::fs::create_dir(&root).unwrap();
    let root = root.canonicalize().unwrap();
    let core = crate::test_runtime::Core::open(&directory.path().join("core")).unwrap();
    let state = core.runtime_state();
    let mut catalog = NativeMediaCatalog::new(state.clone());
    let gate = std::sync::Arc::new((tokio::sync::Notify::new(), tokio::sync::Semaphore::new(5)));
    catalog.read_gate = Some(gate.clone());
    std::fs::write(root.join("keep.txt"), b"generated").unwrap();
    std::fs::write(root.join("remove.rs"), b"generated").unwrap();
    let reference = root.to_str().unwrap();
    catalog.scan_directory(reference).await.unwrap();
    assert_eq!(gate.1.available_permits(), 4);
    state.db.with_conn(|conn| conn.execute_batch("CREATE TEMP TRIGGER reject_rewrite BEFORE UPDATE ON files
        WHEN OLD.file_name IN ('keep.txt','remove.rs') BEGIN SELECT RAISE(ABORT,'unchanged file rewritten'); END;")).unwrap();
    let second = catalog.scan_directory(reference).await.unwrap();
    assert_eq!(second.error, None);
    assert_eq!(second.processed_files, 2);
    assert_eq!(gate.1.available_permits(), 4);
    std::fs::remove_file(root.join("remove.rs")).unwrap();
    catalog.scan_directory(reference).await.unwrap();
    let names = state.db.with_conn(|conn| conn.prepare("SELECT file_name FROM files WHERE kind<>'DIRECTORY'").unwrap()
        .query_map([], |row| row.get::<_, String>(0)).unwrap().collect::<Result<Vec<_>, _>>().unwrap());
    assert_eq!(names, ["keep.txt"]);
    assert_eq!(gate.1.available_permits(), 4);
    state.db.with_conn(|conn| conn.execute_batch("DROP TRIGGER reject_rewrite")).unwrap();
    std::fs::write(root.join("keep.txt"), b"generated change").unwrap();
    let changed = catalog.scan_directory(reference).await.unwrap();
    assert_eq!(changed.error, None);
    assert_eq!(gate.1.available_permits(), 3);
    core.stop_core().await;
}

#[tokio::test]
async fn failed_reconciliation_returns_its_error_without_replacing_rebuild_progress() {
    let directory = directory_scan_fixture();
    let source = directory.path().join("source");
    std::fs::create_dir(&source).unwrap();
    let core = crate::test_runtime::Core::open(&directory.path().join("core")).unwrap();
    let state = core.runtime_state();
    let catalog = NativeMediaCatalog::new(state.clone());
    let before = catalog
        .scan_directory(source.to_str().unwrap())
        .await
        .unwrap();
    let mut events = state.events.subscribe();
    let error = catalog
        .scan_directories(
            vec![
                directory
                    .path()
                    .join("missing")
                    .to_string_lossy()
                    .into_owned(),
            ],
            Purpose::Reconcile,
        )
        .await
        .unwrap_err();
    assert!(!error.is_empty());
    assert_eq!(
        plain_libs::serde_json::to_value(state.media_scans.snapshot().unwrap()).unwrap(),
        plain_libs::serde_json::to_value(Some(before)).unwrap()
    );
    assert!(events.try_recv().is_err());
    core.stop_core().await;
}

#[cfg(target_os = "macos")]
#[tokio::test]
async fn native_directory_arrival_preserves_foreground_scan_progress() {
    let directory = directory_scan_fixture();
    let source = directory.path().join("source");
    let incoming = directory.path().join("incoming");
    let incoming_again = directory.path().join("incoming-again");
    std::fs::create_dir(&source).unwrap();
    std::fs::create_dir(&incoming).unwrap();
    std::fs::write(source.join("existing.txt"), b"existing").unwrap();
    for index in 0..3 {
        std::fs::write(incoming.join(format!("document-{index}.txt")), b"incoming").unwrap();
    }
    std::fs::create_dir(&incoming_again).unwrap();
    std::fs::write(incoming_again.join("another.txt"), b"another").unwrap();
    let core = crate::test_runtime::Core::open(&directory.path().join("core")).unwrap();
    let state = core.runtime_state();
    let catalog = NativeMediaCatalog::new(state.clone());
    catalog
        .scan_directory(source.to_str().unwrap())
        .await
        .unwrap();
    let before = state.media_scans.snapshot().unwrap().unwrap();
    let mut progress = state.events.subscribe();
    let (send, mut receive) = tokio::sync::mpsc::unbounded_channel();
    let mut watcher = crate::features::services::files::media_watch::start(
        &[source.clone()],
        None,
        move |event| {
            let catalog = catalog.clone();
            let send = send.clone();
            async move {
                let captured = event.clone();
                catalog.apply_watch_event(event).await?;
                let snapshot = catalog.state.media_scans.snapshot()?.unwrap();
                let _ = send.send((captured, snapshot));
                Ok(())
            }
        },
    )
    .unwrap();
    watcher.ready.wait_for(|ready| *ready).await.unwrap();
    for (incoming, destination) in [
        (incoming, source.join("arrived")),
        (incoming_again, source.join("arrived-again")),
    ] {
        std::fs::rename(&incoming, &destination).unwrap();
        let (_, after) = tokio::time::timeout(std::time::Duration::from_secs(15), async {
            while let Some((event, snapshot)) = receive.recv().await {
                if event.paths.contains(&destination) {
                    return (event, snapshot);
                }
            }
            panic!("native watcher closed before the directory event");
        })
        .await
        .unwrap();
        let mut events = Vec::new();
        while let Ok(event) = progress.try_recv() {
            if event.event_type == crate::infrastructure::events::MEDIA_SCAN_PROGRESS {
                events.push(plain_libs::serde_json::from_str::<plain_libs::serde_json::Value>(&event.payload).unwrap());
            }
        }
        assert!(
            events.is_empty(),
            "background scans must not publish rebuild progress"
        );
        assert_eq!(
            plain_libs::serde_json::to_value(after).unwrap(),
            plain_libs::serde_json::to_value(&before).unwrap()
        );
    }
    drop(watcher);
    assert_eq!(
        state
            .db
            .media_file_count(crate::features::enums::DataType::Doc)
            .unwrap(),
        5
    );
    core.stop_core().await;
}

#[tokio::test]
async fn watcher_file_removal_does_not_rescan_its_parent() {
    use plain_libs::file_events::event::{EventKind, ModifyKind, RemoveKind, RenameMode};
    for kind in [
        EventKind::Remove(RemoveKind::File),
        EventKind::Modify(ModifyKind::Name(RenameMode::Any)),
        EventKind::Remove(RemoveKind::Folder),
    ] {
        let directory = directory_scan_fixture();
        let source = directory.path().join("source");
        std::fs::create_dir(&source).unwrap();
        let removed = source.join("removed.txt");
        let sibling = source.join("sibling.txt");
        if kind == EventKind::Remove(RemoveKind::Folder) {
            std::fs::create_dir(&removed).unwrap();
            std::fs::write(removed.join("nested.txt"), b"removed").unwrap();
        } else {
            std::fs::write(&removed, b"removed").unwrap();
        }
        std::fs::write(&sibling, b"sibling").unwrap();
        let core = crate::test_runtime::Core::open(&directory.path().join("core")).unwrap();
        let state = core.runtime_state();
        let catalog = NativeMediaCatalog::new(state.clone());
        catalog
            .scan_directory(source.to_str().unwrap())
            .await
            .unwrap();
        let scan_id = state.media_scans.snapshot().unwrap().unwrap().id;
        let sibling_id = catalog
            .path_identities(&sibling).await
            .unwrap()
            .pop()
            .unwrap()
            .file_id;
        if removed.is_dir() {
            std::fs::remove_dir_all(&removed).unwrap();
        } else {
            std::fs::remove_file(&removed).unwrap();
        }
        catalog
            .apply_watch_event(plain_libs::file_events::Event::new(kind).add_path(removed.clone()))
            .await
            .unwrap();
        assert_eq!(
            state.media_scans.snapshot().unwrap().unwrap().id,
            scan_id,
            "removing one file must not start a directory scan"
        );
        assert_eq!(
            catalog
                .count(crate::features::enums::DataType::Doc)
                .unwrap(),
            1
        );
        assert!(catalog.path_identities(&removed).await.unwrap().is_empty());
        assert_eq!(
            catalog
                .path_identities(&sibling).await
                .unwrap()
                .pop()
                .unwrap()
                .file_id,
            sibling_id
        );
        assert_eq!(std::fs::read(&sibling).unwrap(), b"sibling");
        core.stop_core().await;
    }
}

#[tokio::test]
async fn watcher_file_changes_only_index_the_changed_file() {
    let directory = directory_scan_fixture();
    let source = directory.path().join("source");
    std::fs::create_dir(&source).unwrap();
    let core = crate::test_runtime::Core::open(&directory.path().join("core")).unwrap();
    let state = core.runtime_state();
    let catalog = NativeMediaCatalog::new(state.clone());
    catalog
        .scan_directory(source.to_str().unwrap())
        .await
        .unwrap();
    let scan_id = state.media_scans.snapshot().unwrap().unwrap().id;
    let sibling = source.join("unreported.txt");
    std::fs::write(&sibling, b"unreported").unwrap();
    let changed = source.join("changed.txt");
    for kind in [
        plain_libs::file_events::EventKind::Create(plain_libs::file_events::event::CreateKind::File),
        plain_libs::file_events::EventKind::Modify(plain_libs::file_events::event::ModifyKind::Any),
    ] {
        std::fs::write(&changed, b"changed").unwrap();
        catalog
            .apply_watch_event(plain_libs::file_events::Event::new(kind).add_path(changed.clone()))
            .await
            .unwrap();
        assert_eq!(state.media_scans.snapshot().unwrap().unwrap().id, scan_id);
        assert_eq!(
            catalog
                .count(crate::features::enums::DataType::Doc)
                .unwrap(),
            1,
            "a single-file event must not discover an unrelated sibling"
        );
    }
    core.stop_core().await;
}

#[cfg(feature = "runtime-media")]
#[tokio::test]
async fn file_scan_cancel_aborts_pending_reads_and_keeps_catalog_unchanged() {
    use crate::features::services::files::media_scans::Status;
    let directory = directory_scan_fixture();
    let path = directory.path().join("report.txt");
    std::fs::write(&path, "document").unwrap();
    let core = crate::test_runtime::Core::open(directory.path()).unwrap();
    let mut catalog = NativeMediaCatalog::new(core.runtime_state());
    let gate = std::sync::Arc::new((tokio::sync::Notify::new(), tokio::sync::Semaphore::new(0)));
    catalog.read_gate = Some(gate.clone());
    let (_generation, mut requests) =
        crate::test_support::HostRequests::connect(&core.runtime_state().host);
    let worker = tokio::spawn({
        let catalog = catalog.clone();
        let path = path.clone();
        async move {
            catalog
                .scan_files(
                    crate::features::enums::DataType::Doc,
                    vec![path.to_str().unwrap().into()],
                )
                .await
        }
    });
    tokio::time::timeout(std::time::Duration::from_secs(5), gate.0.notified())
        .await
        .unwrap();
    assert_eq!(
        catalog.file_scan_status().unwrap().unwrap().status,
        Status::Running
    );
    assert!(
        catalog
            .scan_files(crate::features::enums::DataType::Doc, vec![])
            .await
            .is_err()
    );
    assert_eq!(
        catalog.cancel_file_scan().unwrap().unwrap().status,
        Status::Canceling
    );
    let result = worker.await.unwrap().unwrap();
    assert_eq!(result.status, Status::Canceled);
    assert_eq!(result.processed_files, 0);
    assert!(requests.try_recv().is_err());
    assert_eq!(
        catalog
            .count(crate::features::enums::DataType::Doc)
            .unwrap(),
        0
    );
    assert_eq!(
        catalog
            .scan_files(crate::features::enums::DataType::Doc, vec![])
            .await
            .unwrap()
            .status,
        Status::Completed
    );
    core.stop_core().await;
    assert!(catalog.file_scan_status().is_err());
    assert!(core.runtime_state().media_scans.begin(1).is_err());
}

#[cfg(feature = "runtime-media")]
#[tokio::test]
async fn aborted_scan_future_releases_the_shared_job_and_failed_scans_report_partial_progress() {
    use crate::features::services::files::media_scans::Status;
    let directory = directory_scan_fixture();
    let path = directory.path().join("report.txt");
    std::fs::write(&path, "document").unwrap();
    let core = crate::test_runtime::Core::open(directory.path()).unwrap();
    let mut catalog = NativeMediaCatalog::new(core.runtime_state());
    let gate = std::sync::Arc::new((tokio::sync::Notify::new(), tokio::sync::Semaphore::new(0)));
    catalog.read_gate = Some(gate.clone());
    let (_generation, mut requests) =
        crate::test_support::HostRequests::connect(&core.runtime_state().host);
    let worker = tokio::spawn({
        let catalog = catalog.clone();
        let path = path.clone();
        async move {
            catalog
                .scan_files(
                    crate::features::enums::DataType::Doc,
                    vec![path.to_str().unwrap().into()],
                )
                .await
        }
    });
    tokio::time::timeout(std::time::Duration::from_secs(5), gate.0.notified())
        .await
        .unwrap();
    worker.abort();
    assert!(worker.await.unwrap_err().is_cancelled());
    assert_eq!(
        catalog.file_scan_status().unwrap().unwrap().status,
        Status::Canceled
    );
    catalog.read_gate = None;
    let not_a_file = directory.path().join("folder");
    std::fs::create_dir(&not_a_file).unwrap();
    let result = catalog
        .scan_files(
            crate::features::enums::DataType::Doc,
            vec![
                path.to_str().unwrap().into(),
                not_a_file.to_str().unwrap().into(),
            ],
        )
        .await
        .unwrap();
    assert_eq!(result.status, Status::Failed);
    assert_eq!(result.total_files, Some(2));
    assert_eq!(result.processed_files, 1);
    assert!(
        result.error.as_deref().unwrap_or_default().contains("is not a regular file"),
        "{:?}",
        result.error
    );
    assert_eq!(
        catalog
            .count(crate::features::enums::DataType::Doc)
            .unwrap(),
        1
    );
    assert!(requests.try_recv().is_err());
    core.stop_core().await;
}

#[cfg(feature = "runtime-media")]
#[tokio::test]
async fn directory_scan_cancellation_preserves_basic_facts_before_metadata() {
    use crate::features::services::files::media_scans::Status;
    let directory = directory_scan_fixture();
    let core = crate::test_runtime::Core::open(&directory.path().join("core")).unwrap();
    let mut catalog = NativeMediaCatalog::new(core.runtime_state());
    crate::features::services::files::indexing::set_directories(
        &catalog.state.db,
        &[directory.path().to_string_lossy().into_owned()],
    )
    .unwrap();
    catalog.configure_scan_directories(None).unwrap();
    let root = directory.path().join("files");
    std::fs::create_dir(&root).unwrap();
    std::fs::write(root.join("visible.txt"), b"data").unwrap();
    let gate = std::sync::Arc::new((tokio::sync::Notify::new(), tokio::sync::Semaphore::new(0)));
    catalog.read_gate = Some(gate.clone());
    let (_generation, mut requests) =
        crate::test_support::HostRequests::connect(&core.runtime_state().host);
    let worker = tokio::spawn({
        let catalog = catalog.clone();
        let root = root.to_str().unwrap().to_owned();
        async move { catalog.scan_directory(&root).await }
    });
    tokio::time::timeout(std::time::Duration::from_secs(5), gate.0.notified())
        .await
        .unwrap();
    assert_eq!(
        catalog.file_scan_status().unwrap().unwrap().total_files,
        Some(1)
    );
    assert!(catalog.configure_scan_directories(None).is_err());
    catalog.cancel_file_scan().unwrap();
    let result = worker.await.unwrap().unwrap();
    assert_eq!(result.status, Status::Canceled);
    assert_eq!(result.processed_files, 1);
    assert_eq!(
        catalog
            .count(crate::features::enums::DataType::Doc)
            .unwrap(),
        1
    );
    assert!(requests.try_recv().is_err());
    gate.1.add_permits(2);
    let resumed = catalog.scan_directory(root.to_str().unwrap()).await.unwrap();
    assert_eq!(resumed.error, None);
    assert_eq!(gate.1.available_permits(), 1);
    core.stop_core().await;
}

#[cfg(feature = "runtime-media")]
#[tokio::test]
async fn directory_scan_cancellation_after_discovery_preserves_all_basic_facts() {
    use crate::features::services::files::media_scans::Status;
    let directory = directory_scan_fixture();
    let root = directory.path().join("files");
    std::fs::create_dir(&root).unwrap();
    for index in 0..96 {
        std::fs::write(root.join(format!("{index}.txt")), b"data").unwrap();
    }
    let core = crate::test_runtime::Core::open(&directory.path().join("core")).unwrap();
    let stale_path = root.join("previous.rs");
    std::fs::write(&stale_path, b"previous").unwrap();
    let stale = core
        .runtime_state()
        .db
        .record_file_paths(&[stale_path.to_str().unwrap().into()], None)
        .unwrap()
        .remove(0);
    std::fs::remove_file(stale_path).unwrap();
    let mut catalog = NativeMediaCatalog::new(core.runtime_state());
    crate::features::services::files::indexing::set_directories(
        &catalog.state.db,
        &[directory.path().to_string_lossy().into_owned()],
    )
    .unwrap();
    catalog.configure_scan_directories(None).unwrap();
    let gate = std::sync::Arc::new((tokio::sync::Notify::new(), tokio::sync::Semaphore::new(0)));
    catalog.read_gate = Some(gate.clone());
    let (_generation, mut requests) =
        crate::test_support::HostRequests::connect(&core.runtime_state().host);
    let worker = tokio::spawn({
        let catalog = catalog.clone();
        let root = root.to_str().unwrap().to_owned();
        async move { catalog.scan_directory(&root).await }
    });
    tokio::time::timeout(std::time::Duration::from_secs(5), gate.0.notified())
        .await
        .unwrap();
    catalog.cancel_file_scan().unwrap();
    let result = worker.await.unwrap().unwrap();
    assert_eq!(result.status, Status::Canceled);
    assert_eq!(result.processed_files, 96);
    assert_eq!(result.total_files, Some(96));
    assert!(requests.try_recv().is_err());
    assert_eq!(
        catalog
            .count(crate::features::enums::DataType::Doc)
            .unwrap(),
        96
    );
    assert!(core.runtime_state().db.file(&stale.id).unwrap().is_some());
    core.stop_core().await;
}

#[cfg(feature = "runtime-media")]
#[tokio::test]
async fn source_directory_scan_keeps_one_session_across_roots_and_partial_failure() {
    use crate::features::services::files::media_scans::Status;
    let directory = directory_scan_fixture();
    let roots = [
        directory.path().join("first"),
        directory.path().join("second"),
    ];
    for root in &roots {
        std::fs::create_dir_all(root).unwrap();
        std::fs::write(root.join("document.txt"), b"document").unwrap();
    }
    let core = crate::test_runtime::Core::open(&directory.path().join("core")).unwrap();
    let mut catalog = NativeMediaCatalog::new(core.runtime_state());
    crate::features::services::files::indexing::set_directories(
        &catalog.state.db,
        &[directory.path().to_string_lossy().into_owned()],
    )
    .unwrap();
    catalog.configure_scan_directories(None).unwrap();
    let sources = roots
        .iter()
        .map(|root| root.to_str().unwrap().to_owned())
        .collect::<Vec<_>>();
    crate::features::services::files::indexing::set_directories(&catalog.state.db, &sources)
        .unwrap();
    catalog.configure_scan_directories(None).unwrap();
    let gate = std::sync::Arc::new((tokio::sync::Notify::new(), tokio::sync::Semaphore::new(0)));
    catalog.read_gate = Some(gate.clone());
    let (_generation, mut requests) =
        crate::test_support::HostRequests::connect(&core.runtime_state().host);
    let worker = tokio::spawn({
        let catalog = catalog.clone();
        let sources = sources.clone();
        async move { catalog.scan_directories(sources, Purpose::Rebuild).await }
    });
    let mut session_id = None;
    for _ in 0..2 {
        tokio::time::timeout(std::time::Duration::from_secs(5), gate.0.notified())
            .await
            .unwrap();
        let snapshot = catalog.file_scan_status().unwrap().unwrap();
        assert_eq!(snapshot.status, Status::Running);
        assert_eq!(snapshot.processed_files, 2);
        assert_eq!(snapshot.total_files, Some(2));
        if let Some(id) = &session_id {
            assert_eq!(*id, snapshot.id);
        } else {
            session_id = Some(snapshot.id);
        }
        gate.1.add_permits(1);
    }
    let result = worker.await.unwrap().unwrap();
    assert_eq!(result.status, Status::Completed);
    assert_eq!(result.total_files, Some(2));
    assert_eq!(result.processed_files, 2);
    assert_eq!(
        catalog
            .count(crate::features::enums::DataType::Doc)
            .unwrap(),
        2
    );

    catalog.read_gate = None;
    crate::features::services::files::indexing::set_directories(
        &catalog.state.db,
        &[directory.path().to_string_lossy().into_owned()],
    )
    .unwrap();
    catalog.configure_scan_directories(None).unwrap();
    let result = catalog
        .scan_directories(
            vec![
                sources[0].clone(),
                directory
                    .path()
                    .join("missing")
                    .to_str()
                    .unwrap()
                    .to_owned(),
            ],
            Purpose::Rebuild,
        )
        .await
        .unwrap();
    assert!(requests.try_recv().is_err());
    assert_eq!(result.status, Status::Failed);
    assert_eq!(result.processed_files, 1);
    assert_eq!(result.total_files, None);
    assert!(result.error.is_some());
    assert_ne!(
        result.id,
        catalog
            .scan_directories(Vec::new(), Purpose::Rebuild)
            .await
            .unwrap()
            .id
    );
    core.stop_core().await;
}

#[cfg(feature = "runtime-media")]
#[tokio::test]
async fn background_source_scan_is_busy_before_the_first_read_and_core_stop_joins_it() {
    let directory = directory_scan_fixture();
    let root = directory.path().join("library");
    std::fs::create_dir_all(&root).unwrap();
    std::fs::write(root.join("document.txt"), b"document").unwrap();
    let core = crate::test_runtime::Core::open(&directory.path().join("core")).unwrap();
    let mut catalog = NativeMediaCatalog::new(core.runtime_state());
    crate::features::services::files::indexing::set_directories(
        &catalog.state.db,
        &[directory.path().to_string_lossy().into_owned()],
    )
    .unwrap();
    catalog.configure_scan_directories(None).unwrap();
    crate::features::services::files::indexing::set_directories(
        &catalog.state.db,
        &[root.to_str().unwrap().to_owned()],
    )
    .unwrap();
    catalog.configure_scan_directories(None).unwrap();
    let gate = std::sync::Arc::new((tokio::sync::Notify::new(), tokio::sync::Semaphore::new(0)));
    catalog.read_gate = Some(gate.clone());
    let (_generation, mut requests) =
        crate::test_support::HostRequests::connect(&core.runtime_state().host);
    let started = catalog.start_volume_scan(None).unwrap().unwrap();
    assert_eq!(catalog.start_volume_scan(None).unwrap().unwrap().id, started.id);
    tokio::time::timeout(std::time::Duration::from_secs(5), gate.0.notified())
        .await
        .unwrap();
    assert_eq!(catalog.file_scan_status().unwrap().unwrap().id, started.id);
    core.stop_core().await;
    assert_eq!(
        core.runtime_state()
            .media_scans
            .snapshot()
            .unwrap()
            .unwrap()
            .status,
        crate::features::services::files::media_scans::Status::Canceled
    );
    assert!(requests.try_recv().is_err());
    assert_eq!(
        crate::features::services::files::media_catalog::count(
            &core.runtime_state().db,
            &core.runtime_state().prefs,
            crate::features::enums::DataType::Doc,
            ""
        )
        .unwrap(),
        1
    );
}

#[cfg(feature = "runtime-media")]
#[tokio::test]
async fn native_catalog_records_and_removal_publish_one_typed_change_per_batch() {
    let directory = plain_libs::temporary::tempdir().unwrap();
    let path = directory.path().join("song.mp3");
    std::fs::write(&path, b"unrecognized audio bytes").unwrap();
    let path = path.canonicalize().unwrap();
    let core = crate::test_runtime::Core::open(directory.path()).unwrap();
    let catalog = NativeMediaCatalog::new(core.runtime_state());
    let mut events = core.runtime_state().events.subscribe();
    let file = crate::features::media::file_facts::read_file_metadata(
        &path,
        crate::features::enums::DataType::Audio,
    )
    .unwrap();
    catalog.record_files(&[file.clone(), file]).unwrap();
    let event = events.try_recv().unwrap();
    assert_eq!(
        event.event_type,
        crate::infrastructure::events::MEDIA_UPDATED
    );
    assert_eq!(event.payload, r#"{"types":["AUDIO"]}"#);
    assert!(events.try_recv().is_err());
    assert_eq!(catalog.forget_path(path.to_str().unwrap()).unwrap(), 1);
    assert_eq!(
        events.try_recv().unwrap().event_type,
        crate::infrastructure::events::MEDIA_UPDATED
    );
    assert!(events.try_recv().is_err());
    assert_eq!(catalog.forget_path(path.to_str().unwrap()).unwrap(), 0);
    assert!(events.try_recv().is_err());
    core.stop_core().await;
}

fn directory_scan_fixture() -> plain_libs::temporary::TempDir {
    let home = std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" })
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")));
    plain_libs::temporary::Builder::new()
        .prefix("media-scan-")
        .tempdir_in(home)
        .unwrap()
}

#[cfg(feature = "runtime-media")]
#[tokio::test]
async fn basic_catalog_is_searchable_before_a_blocked_media_probe() {
    let directory = directory_scan_fixture();
    let source = directory.path().join("source");
    std::fs::create_dir(&source).unwrap();
    std::fs::write(source.join("document.txt"), b"document").unwrap();
    std::fs::write(source.join("source.rs"), b"fn main() {}").unwrap();
    let core = crate::test_runtime::Core::open(&directory.path().join("core")).unwrap();
    let mut catalog = NativeMediaCatalog::new(core.runtime_state());
    let gate = std::sync::Arc::new((tokio::sync::Notify::new(), tokio::sync::Semaphore::new(0)));
    catalog.read_gate = Some(gate.clone());
    let worker = tokio::spawn({
        let catalog = catalog.clone();
        let source = source.clone();
        async move { catalog.scan_directory(source.to_str().unwrap()).await }
    });
    tokio::time::timeout(std::time::Duration::from_secs(5), gate.0.notified())
        .await
        .unwrap();
    let rows = crate::features::services::files::indexed::native(
        &core.runtime_state().db,
        "text:source.rs",
        0,
        10,
        crate::features::prefs::settings::FileSortBy::NameAsc,
        false,
    )
    .unwrap();
    assert_eq!(rows.as_array().unwrap().len(), 1);
    assert_eq!(catalog.count(DataType::Doc).unwrap(), 1);
    let progress = catalog.file_scan_status().unwrap().unwrap();
    assert_eq!(progress.total_files, Some(2));
    assert_eq!(progress.processed_files, 2);
    gate.1.add_permits(1);
    assert_eq!(
        worker.await.unwrap().unwrap().status,
        crate::features::services::files::media_scans::Status::Completed
    );
}

#[cfg(feature = "runtime-media")]
#[tokio::test]
async fn exclusion_changes_remove_results_and_reinclude_without_touching_originals() {
    let directory = directory_scan_fixture();
    let source = directory.path().join("source");
    let private = source.join("private");
    std::fs::create_dir_all(&private).unwrap();
    let original = private.join("report.txt");
    std::fs::write(&original, b"original contents").unwrap();
    let core = crate::test_runtime::Core::open(&directory.path().join("core")).unwrap();
    let state = core.runtime_state();
    let catalog = NativeMediaCatalog::new(state.clone());
    crate::features::services::files::indexing::set_directories(
        &catalog.state.db,
        &[directory.path().to_string_lossy().into_owned()],
    )
    .unwrap();
    catalog.configure_scan_directories(None).unwrap();
    catalog
        .scan_directory(source.to_str().unwrap())
        .await
        .unwrap();
    let id = state
        .db
        .with_conn(|conn| {
            conn.query_row(
                "SELECT file_id FROM file_catalog WHERE file_name='report.txt'",
                [],
                |row| row.get::<_, String>(0),
            )
        })
        .unwrap();
    state
        .db
        .with_conn(|conn| conn.execute("UPDATE files SET favorited=1 WHERE id=?1", [&id]))
        .unwrap();
    let volume = state.db.volumes().unwrap().remove(0);
    let included = volume
        .included_dirs
        .iter()
        .map(|dir| crate::features::files::index_scope::absolute_directory(&volume.path, dir))
        .collect::<Vec<_>>();
    crate::features::services::files::indexing::set(
        &state,
        &volume.id,
        crate::infrastructure::db::FileIndexMode::Blocklist,
        included.clone(),
        vec![private.to_string_lossy().into_owned()],
    )
    .await
    .unwrap();
    assert_eq!(
        crate::features::services::files::indexed::native(
            &state.db,
            "text:report.txt",
            0,
            0,
            crate::features::prefs::settings::FileSortBy::NameAsc,
            true
        )
        .unwrap(),
        plain_libs::serde_json::json!(0)
    );
    catalog
        .scan_file(
            crate::features::enums::DataType::Doc,
            original.to_str().unwrap(),
        )
        .await
        .unwrap();
    catalog
        .scan_completed_files(plain_libs::serde_json::json!({"paths":[original.to_str().unwrap()]}))
        .await
        .unwrap();
    assert_eq!(
        crate::features::services::files::indexed::native(
            &state.db,
            "text:report.txt",
            0,
            0,
            crate::features::prefs::settings::FileSortBy::NameAsc,
            true
        )
        .unwrap(),
        plain_libs::serde_json::json!(0)
    );
    assert_eq!(std::fs::read(&original).unwrap(), b"original contents");
    crate::features::services::files::indexing::set(
        &state,
        &volume.id,
        crate::infrastructure::db::FileIndexMode::Allowlist,
        included,
        vec![],
    )
    .await
    .unwrap();
    state.media_scans.wait_background().await.unwrap();
    assert_eq!(
        crate::features::services::files::indexed::native(
            &state.db,
            "text:report.txt",
            0,
            0,
            crate::features::prefs::settings::FileSortBy::NameAsc,
            true
        )
        .unwrap(),
        plain_libs::serde_json::json!(1)
    );
    assert_eq!(
        state
            .db
            .with_conn(|conn| conn.query_row(
                "SELECT id,favorited,missing FROM files WHERE id=?1",
                [&id],
                |row| Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, bool>(1)?,
                    row.get::<_, bool>(2)?
                ))
            ))
            .unwrap(),
        (id, true, false)
    );
    assert_eq!(std::fs::read(&original).unwrap(), b"original contents");
    core.stop_core().await;
}

#[cfg(feature = "runtime-media")]
#[tokio::test]
async fn an_unmounted_source_is_a_coverage_gap_and_does_not_retire_catalog_rows() {
    let directory = directory_scan_fixture();
    let source = directory.path().join("disk");
    std::fs::create_dir(&source).unwrap();
    let source = source.canonicalize().unwrap();
    let core = crate::test_runtime::Core::open(&directory.path().join("core")).unwrap();
    let state = core.runtime_state();
    let id = state.db.with_conn(|connection| -> plain_libs::rusqlite::Result<String> {
        connection.execute("INSERT INTO volumes(id,identity,path,is_available,index_mode) VALUES('offline-fixture','offline-fixture',?1,1,'BLOCKLIST')", [source.to_str().unwrap()])?;
        let volume_id: String = connection.query_row("SELECT id FROM volumes ORDER BY rowid DESC LIMIT 1", [], |row| row.get(0)).unwrap();
        connection.execute("INSERT INTO files(id,volume_id,path,file_name,kind,updated_at,favorited) VALUES('file-'||'missing.rs',?1,'missing.rs','missing.rs','FILE','2026-01-01T00:00:00.000Z',1)", [volume_id])?;
        Ok("file-missing.rs".into())
    }).unwrap();
    let catalog = NativeMediaCatalog::new(state.clone());
    catalog.configure_scan_directories(None).unwrap();
    let result = catalog.scan_directories(vec![source.to_str().unwrap().to_owned()], Purpose::Rebuild).await.unwrap();
    assert_eq!(
        result.status,
        crate::features::services::files::media_scans::Status::Failed
    );
    assert_eq!(result.total_files, None);
    assert!(result.error.unwrap().contains("volume is offline"));
    let row = state.db.file(&id).unwrap().unwrap();
    assert!(!row.missing);
    assert!(row.favorited);
    assert!(!state.db.volumes().unwrap()[0].is_available);
    core.stop_core().await;
}

#[cfg(feature = "runtime-media")]
#[tokio::test]
async fn watcher_reconciliation_waits_for_the_active_scan() {
    let directory = plain_libs::temporary::tempdir().unwrap();
    let core = crate::test_runtime::Core::open(directory.path()).unwrap();
    let state = core.runtime_state();
    let catalog = NativeMediaCatalog::new(state.clone());
    crate::features::services::files::indexing::set_directories(&catalog.state.db, &[]).unwrap();
    let active = state.media_scans.begin(0).unwrap();
    let reconcile = catalog.apply_watch_event(plain_libs::file_events::Event::new(plain_libs::file_events::EventKind::Other));
    tokio::pin!(reconcile);
    assert!(futures_util::poll!(reconcile.as_mut()).is_pending());
    active.finish(Ok(())).unwrap();
    reconcile.await.unwrap();
    core.stop_core().await;
}

#[cfg(all(unix, feature = "runtime-media"))]
#[tokio::test]
async fn scanning_skips_unreadable_directories_and_preserves_their_existing_rows() {
    use std::os::unix::fs::PermissionsExt;
    let directory = directory_scan_fixture();
    let source = directory.path().join("source");
    let denied = source.join("denied");
    std::fs::create_dir_all(&denied).unwrap();
    let private = denied.join("old.rs");
    std::fs::write(&private, b"private").unwrap();
    let public = source.join("readable.rs");
    std::fs::write(&public, b"public").unwrap();
    let core = crate::test_runtime::Core::open(&directory.path().join("core")).unwrap();
    let state = core.runtime_state();
    let id = state
        .db
        .record_file_paths(&[private.to_str().unwrap().into()], None)
        .unwrap()[0]
        .id
        .clone();
    let catalog = NativeMediaCatalog::new(state.clone());
    std::fs::set_permissions(&denied, std::fs::Permissions::from_mode(0)).unwrap();
    let denied_by_os = std::fs::read_dir(&denied).is_err();
    let result = catalog.scan_directory(source.to_str().unwrap()).await;
    let denied_result = catalog.scan_directory(denied.to_str().unwrap()).await;
    std::fs::set_permissions(&denied, std::fs::Permissions::from_mode(0o700)).unwrap();
    let denied_result = denied_result.unwrap();
    if denied_by_os {
        assert_eq!(
            denied_result.status,
            crate::features::services::files::media_scans::Status::Failed
        );
        assert!(denied_result.error.is_some());
        assert!(matches!(
            denied_result.sources[0].state,
            crate::features::services::files::media_scans::CoverageState::Failed
        ));
    }
    let result = result.unwrap();
    assert_eq!(
        result.status,
        crate::features::services::files::media_scans::Status::Completed
    );
    assert!(result.error.is_none());
    assert!(!state.db.file(&id).unwrap().unwrap().missing);
    assert_eq!(
        state
            .db
            .with_conn(|connection| connection.query_row(
                "SELECT COUNT(*) FROM files WHERE file_name='readable.rs' AND missing=0",
                [],
                |row| row.get::<_, i64>(0)
            ))
            .unwrap(),
        1
    );
    core.stop_core().await;
}

#[cfg(all(target_os = "macos", feature = "runtime-media"))]
#[tokio::test]
async fn automatic_scan_reconciles_files_in_configured_library_packages() {
    let directory = directory_scan_fixture();
    let source = directory.path().join("source");
    let photos = source.join("Archive.photoslibrary");
    let music = source.join("Archive.musiclibrary");
    std::fs::create_dir_all(&photos).unwrap();
    std::fs::create_dir(&music).unwrap();
    let old = photos.join("existing.rs");
    let new = music.join("new.rs");
    let public = source.join("readable.rs");
    std::fs::write(&old, b"previously indexed").unwrap();
    std::fs::write(&new, b"new library file").unwrap();
    std::fs::write(&public, b"ordinary file").unwrap();
    let core = crate::test_runtime::Core::open(&directory.path().join("core")).unwrap();
    let state = core.runtime_state();
    state.db
        .record_file_paths(&[old.to_str().unwrap().into()], None)
        .unwrap();
    std::fs::remove_file(&old).unwrap();
    let catalog = NativeMediaCatalog::new(state.clone());
    let reference = source.to_str().unwrap();
    crate::features::services::files::indexing::set_directories(&state.db, &[reference.into()])
        .unwrap();
    catalog.configure_scan_directories(None).unwrap();
    catalog
        .scan_directories(vec![reference.into()], Purpose::Reconcile)
        .await
        .unwrap();
    assert!(catalog.path_identities(&old).await.unwrap().is_empty());
    assert_eq!(catalog.path_identities(&new).await.unwrap().len(), 1);
    assert_eq!(catalog.path_identities(&public).await.unwrap().len(), 1);
    core.stop_core().await;
}

#[cfg(all(feature = "runtime-media", feature = "media"))]
#[tokio::test]
async fn indexing_finishes_before_thumbnail_decode_and_preserves_disk_cache() {
    use std::sync::atomic::Ordering;
    let sources = directory_scan_fixture();
    let path = sources.path().join("photo.png");
    plain_libs::image::RgbaImage::from_pixel(768, 768, plain_libs::image::Rgba([40, 90, 150, 128]))
        .save(&path)
        .unwrap();
    let data = plain_libs::temporary::tempdir().unwrap();
    let core = crate::test_runtime::Core::open(data.path()).unwrap();
    let state = core.runtime_state();
    let catalog = NativeMediaCatalog::new(state.clone());
    let cache = state.cache.root().join("thumbs");
    std::fs::create_dir_all(&cache).unwrap();
    let retained = cache.join("retained.jpg");
    std::fs::File::create(&retained)
        .unwrap()
        .set_len(257 * 1024 * 1024)
        .unwrap();
    let gate = std::sync::Arc::new(tokio::sync::Semaphore::new(0));
    *state.thumbnails.decode_gate.lock().unwrap() = Some(gate.clone());
    let source_path = path.to_str().unwrap();
    tokio::time::timeout(
        std::time::Duration::from_secs(10),
        catalog.scan_directory(sources.path().to_str().unwrap()),
    )
    .await
    .expect("indexing must finish while decode is blocked")
    .unwrap();
    assert_eq!(catalog.count(DataType::Image).unwrap(), 1);
    assert!(catalog.by_path(DataType::Image, source_path).unwrap().unwrap().thumb_hash.is_none());
    assert!(retained.exists());

    let mut events = state.events.subscribe();
    gate.add_permits(1);
    tokio::time::timeout(std::time::Duration::from_secs(10), async {
        while events.recv().await.unwrap().event_type != crate::infrastructure::events::MEDIA_UPDATED {}
    })
    .await
    .expect("thumbnail batch must publish its committed hash");
    assert!(catalog.by_path(DataType::Image, source_path).unwrap().unwrap().thumb_hash.is_some());
    let request = crate::features::services::images::thumbnails::Request {
        path: path.to_string_lossy().into_owned(),
        width: 128,
        height: 128,
        center_crop: true,
        short_edge: None,
        file_id: String::new(),
        access_order: None,
        file_name: "photo.png".into(),
    };
    let first = state
        .thumbnails
        .get_exact(&state, request.clone())
        .await
        .unwrap()
        .unwrap();
    assert!(first.starts_with(b"\x89PNG\r\n\x1a\n"));
    let second = state
        .thumbnails
        .get_exact(&state, request)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(first.as_ref(), second.as_ref());
    assert_eq!(state.thumbnails.native_decodes.load(Ordering::SeqCst), 1);
    catalog
        .scan_directory(sources.path().to_str().unwrap())
        .await
        .unwrap();
    assert_eq!(state.thumbnails.native_decodes.load(Ordering::SeqCst), 1);
    assert_eq!(
        std::fs::metadata(retained).unwrap().len(),
        257 * 1024 * 1024
    );
    core.stop_core().await;
}

#[cfg(feature = "runtime-media")]
#[tokio::test]
async fn sdk_host_restores_the_configured_index_without_scanning_on_startup() {
    use plain_libs::serde_json::json;
    let directory = directory_scan_fixture();
    let documents = directory.path().join("Documents");
    std::fs::create_dir(&documents).unwrap();
    let fixtures = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("testdata");
    for file in ["audio-tagged.mp3", "video-h264-baseline.mp4"] {
        std::fs::copy(fixtures.join(file), documents.join(file)).unwrap();
    }
    std::fs::write(documents.join("document.pdf"), b"%PDF-1.4\n").unwrap();
    let core = crate::test_runtime::Core::open(&directory.path().join("private")).unwrap();
    let state = core.runtime_state();
    state.file_platform.use_sdk_for_test();
    state
        .media_scans
        .set_defaults(crate::features::files::index_scope::Defaults {
            excluded_directories: vec![],
            excluded_names: vec![],
        })
        .unwrap();
    let (generation, mut requests) = state.host.connect();
    let host = state.host.clone();
    let root = documents.to_string_lossy().into_owned();
    let expected = documents
        .canonicalize()
        .unwrap()
        .to_string_lossy()
        .into_owned();
    crate::features::services::files::indexing::set_directories(
        &state.db,
        std::slice::from_ref(&expected),
    )
    .unwrap();
    let replies = tokio::spawn(async move {
        let mut mount_calls = 0;
        while let Some(request) = requests.recv().await {
            let result = match request["method"].as_str().unwrap() {
                "systemCapabilities" => json!(["MEDIA_SCAN"]),
                "systemMountFacts" => {
                    mount_calls += 1;
                    json!([
                        {"path":root,"driveType":"INTERNAL_STORAGE"},
                        {"path":"/private-data","driveType":"APP"}
                    ])
                }
                "systemAccessFacts" => {
                    assert_eq!(request["params"]["features"], json!(["FILES"]));
                    json!({"granted":{"FILES":true}})
                }
                method => panic!("Unexpected host request: {method}"),
            };
            host.reply(generation, json!({"id":request["id"],"result":result}))
                .unwrap();
        }
        mount_calls
    });
    host_connected(state.clone(), generation).await.unwrap();
    assert_eq!(
        NativeMediaCatalog::new(state.clone())
            .source_directories()
            .unwrap(),
        vec![expected]
    );
    assert!(state.media_scans.snapshot().unwrap().is_none());
    let catalog = NativeMediaCatalog::new(state.clone());
    catalog.start_volume_scan(None).unwrap().unwrap();
    state.media_scans.wait_background().await.unwrap();
    let snapshot = state.media_scans.snapshot().unwrap().unwrap();
    assert_eq!(
        snapshot.status,
        crate::features::services::files::media_scans::Status::Completed,
        "{snapshot:?}"
    );
    for kind in [DataType::Audio, DataType::Video, DataType::Doc] {
        assert_eq!(catalog.count(kind).unwrap(), 1, "{kind:?}");
    }
    state.host.disconnect(generation);
    assert_eq!(replies.await.unwrap(), 1);
    core.stop_core().await;
}

#[cfg(feature = "runtime-media")]
#[tokio::test]
async fn changed_index_directories_refresh_all_shared_media_lists_without_copying() {
    let directory = directory_scan_fixture();
    let folders: Vec<_> = ["Documents", "Music"]
        .into_iter()
        .map(|name| directory.path().join(name))
        .collect();
    let fixtures = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("testdata");
    for folder in &folders {
        std::fs::create_dir(folder).unwrap();
        for name in ["audio-tagged.mp3", "video-h264-baseline.mp4"] {
            std::fs::copy(fixtures.join(name), folder.join(name)).unwrap();
        }
        std::fs::write(folder.join("document.pdf"), b"%PDF-1.4\n").unwrap();
    }
    let core = crate::test_runtime::Core::open(&directory.path().join("private")).unwrap();
    let state = core.runtime_state();
    state
        .media_scans
        .set_defaults(crate::features::files::index_scope::Defaults {
            excluded_directories: vec![],
            excluded_names: vec![],
        })
        .unwrap();
    let catalog = NativeMediaCatalog::new(state.clone());
    catalog.configure_scan_directories(None).unwrap();
    let volume_id = state.db.register_volume(&folders[0]).unwrap().unwrap();
    for indices in [&[0][..], &[0, 1], &[1]] {
        let included = indices
            .iter()
            .map(|&index| folders[index].to_string_lossy().into_owned())
            .collect();
        crate::features::services::files::indexing::set(
            &state,
            &volume_id,
            crate::infrastructure::db::FileIndexMode::Allowlist,
            included,
            Vec::new(),
        )
        .await
        .unwrap();
        state.media_scans.wait_background().await.unwrap();
        let expected = indices.len() as i64;
        for kind in [DataType::Audio, DataType::Video, DataType::Doc] {
            assert_eq!(catalog.count(kind).unwrap(), expected, "{kind:?}");
        }
    }
    assert_eq!(
        std::fs::read(folders[0].join("audio-tagged.mp3")).unwrap(),
        std::fs::read(fixtures.join("audio-tagged.mp3")).unwrap()
    );
    assert!(folders[0].join("document.pdf").is_file());
    core.stop_core().await;
}

#[cfg(feature = "runtime-media")]
#[tokio::test]
async fn directory_scan_streams_filtered_files_before_the_final_total() {
    let directory = directory_scan_fixture();
    let root = directory.path().join("source");
    for folder in [
        "keep",
        "target",
        "node_modules",
        ".hidden",
        "excluded",
        "reports",
        "data",
        "repository/.git",
        "linked",
        "archive.git/objects",
        "archive.git/refs",
    ] {
        std::fs::create_dir_all(root.join(folder)).unwrap();
        std::fs::write(root.join(folder).join("sample.rs"), b"source").unwrap();
    }
    std::fs::write(root.join("visible.txt"), b"document").unwrap();
    std::fs::write(root.join(".hidden-file.rs"), b"hidden").unwrap();
    std::fs::write(root.join("repository/source.rs"), b"source").unwrap();
    std::fs::write(
        root.join("linked/.git"),
        b"gitdir: ../repository/.git/worktrees/linked\n",
    )
    .unwrap();
    std::fs::write(root.join("archive.git/HEAD"), b"ref: refs/heads/main\n").unwrap();

    let core = crate::test_runtime::Core::open(&directory.path().join("core")).unwrap();
    let state = core.runtime_state();
    let defaults = crate::features::files::index_scope::defaults();
    state.media_scans.set_defaults(defaults).unwrap();
    let catalog = NativeMediaCatalog::new(state.clone());
    crate::features::services::files::indexing::set_directories(
        &catalog.state.db,
        &[root.to_string_lossy().into_owned()],
    )
    .unwrap();
    let volume = state.db.volumes().unwrap().remove(0);
    let excluded = root.join("excluded");
    let relative = excluded
        .strip_prefix(&volume.path)
        .unwrap()
        .to_string_lossy()
        .into_owned();
    state
        .db
        .set_volume_index(
            &volume.id,
            crate::infrastructure::db::FileIndexMode::Blocklist,
            &[],
            &[relative],
        )
        .unwrap();
    catalog.configure_scan_directories(None).unwrap();
    let mut previous = Vec::new();
    for name in ["repository/previous.rs", ".previous.rs"] {
        let path = root.join(name);
        std::fs::write(&path, b"previous").unwrap();
        previous.push(
            state
                .db
                .record_file_paths(&[path.to_string_lossy().into_owned()], None)
                .unwrap()
                .remove(0),
        );
        std::fs::remove_file(&path).unwrap();
    }
    let mut events = state.events.subscribe();
    let result = catalog
        .scan_directory(root.to_str().unwrap())
        .await
        .unwrap();
    assert_eq!(result.total_files, Some(4));
    assert_eq!(result.processed_files, 4);
    let mut streamed = false;
    let mut counted = false;
    let mut indexed = 0;
    while let Ok(event) = events.try_recv() {
        if event.event_type != crate::infrastructure::events::MEDIA_SCAN_PROGRESS { continue; }
        let progress: plain_libs::serde_json::Value = plain_libs::serde_json::from_str(&event.payload).unwrap();
        let current = progress["indexed"].as_u64().unwrap();
        assert!(current >= indexed && current <= 4, "invalid committed file progress: {progress}");
        indexed = current;
        if progress["total"].is_null() {
            assert!(!counted, "the known total must not become unknown again");
            streamed |= current > 0;
        } else {
            assert_eq!(progress["total"], 4);
            counted = true;
        }
    }
    assert!(streamed && counted);
    assert_eq!(indexed, 4);
    assert_eq!(
        state
            .db
            .with_conn(|c| c.query_row(
                "SELECT COUNT(*) FROM files WHERE kind != 'DIRECTORY'",
                [],
                |r| r.get::<_, i64>(0)
            ))
            .unwrap(),
        4
    );
    for previous in previous {
        assert!(state.db.file(&previous.id).unwrap().is_none());
    }
    assert!(
        crate::features::services::files::native_scan::completed(
            &state.db,
            &state.media_scans,
            &state.directory,
            vec![
                root.join("repository/source.rs")
                    .to_string_lossy()
                    .into_owned(),
                root.join(".hidden-file.rs").to_string_lossy().into_owned(),
            ],
        )
        .await
        .unwrap()
        .is_empty()
    );
    core.stop_core().await;
}

#[cfg(feature = "runtime-media")]
#[tokio::test]
async fn watcher_reconciliation_does_not_restart_a_canceled_scan() {
    use crate::features::services::files::media_scans::Status;
    let directory = plain_libs::temporary::tempdir().unwrap();
    let core = crate::test_runtime::Core::open(directory.path()).unwrap();
    let state = core.runtime_state();
    let catalog = NativeMediaCatalog::new(state.clone());
    crate::features::services::files::indexing::set_directories(&catalog.state.db, &[]).unwrap();
    let active = state.media_scans.begin(10).unwrap();
    let id = state.media_scans.snapshot().unwrap().unwrap().id;
    let reconcile = catalog.apply_watch_event(plain_libs::file_events::Event::new(plain_libs::file_events::EventKind::Other));
    tokio::pin!(reconcile);
    assert!(futures_util::poll!(reconcile.as_mut()).is_pending());
    catalog.cancel_file_scan().unwrap();
    active.finish(Err("Media scan canceled".into())).unwrap();
    reconcile.await.unwrap();
    let stopped = state.media_scans.snapshot().unwrap().unwrap();
    assert_eq!(stopped.id, id);
    assert_eq!(stopped.status, Status::Canceled);
    let mut progress = state.events.subscribe();
    catalog
        .apply_watch_event(plain_libs::file_events::Event::new(plain_libs::file_events::EventKind::Other))
        .await
        .unwrap();
    assert_eq!(
        plain_libs::serde_json::to_value(state.media_scans.snapshot().unwrap()).unwrap(),
        plain_libs::serde_json::to_value(Some(stopped)).unwrap()
    );
    assert!(state.media_scans.wait_idle().await.unwrap());
    while let Ok(event) = progress.try_recv() {
        assert_ne!(
            event.event_type,
            crate::infrastructure::events::MEDIA_SCAN_PROGRESS
        );
    }
    core.stop_core().await;
}

#[cfg(feature = "runtime-media")]
#[tokio::test]
async fn directory_scan_batches_records_and_reconciles_unseen_rows() {
    let directory = directory_scan_fixture();
    let root = directory.path().join("files");
    let other = directory.path().join("files-other");
    std::fs::create_dir_all(&root).unwrap();
    std::fs::create_dir_all(&other).unwrap();
    let core = crate::test_runtime::Core::open(&directory.path().join("core")).unwrap();
    let state = core.runtime_state();
    let catalog = NativeMediaCatalog::new(state.clone());
    let stale = root.join("gone.rs");
    let outside = other.join("kept.rs");
    let git = root.join("repository");
    std::fs::create_dir_all(git.join(".git")).unwrap();
    let excluded = git.join("old.rs");
    let hidden = root.join(".old.rs");
    for path in [&stale, &outside, &excluded, &hidden] {
        std::fs::write(path, b"old").unwrap();
    }
    let old = state
        .db
        .record_file_paths(
            &[
                stale.to_str().unwrap().into(),
                excluded.to_str().unwrap().into(),
                hidden.to_str().unwrap().into(),
            ],
            None,
        )
        .unwrap();
    let outside_id = state
        .db
        .record_file_paths(&[outside.to_str().unwrap().into()], None)
        .unwrap()
        .remove(0)
        .id;
    std::fs::remove_file(stale).unwrap();
    for index in 0..SCAN_BATCH_SIZE * 2 + 1 {
        std::fs::write(root.join(format!("{index}.rs")), b"source").unwrap();
    }
    let mut events = state.events.subscribe();
    let result = catalog
        .scan_directory(root.to_str().unwrap())
        .await
        .unwrap();
    assert_eq!(result.total_files, Some(SCAN_BATCH_SIZE * 2 + 1));
    assert_eq!(result.processed_files, SCAN_BATCH_SIZE * 2 + 1);
    for row in old {
        assert!(state.db.file(&row.id).unwrap().is_none());
    }
    assert!(state.db.file(&outside_id).unwrap().is_some());
    assert!(excluded.exists() && hidden.exists() && outside.exists());
    let mut catalog_updates = 0;
    let mut recorded_counts = std::collections::BTreeSet::new();
    while let Ok(event) = events.try_recv() {
        if event.event_type == crate::infrastructure::events::MEDIA_UPDATED {
            catalog_updates += 1;
        }
        if event.event_type == crate::infrastructure::events::MEDIA_SCAN_PROGRESS {
            let payload: plain_libs::serde_json::Value = plain_libs::serde_json::from_str(&event.payload).unwrap();
            let count = payload["indexed"].as_u64().unwrap() as usize;
            if count > 0 {
                recorded_counts.insert(count);
            }
        }
    }
    assert_eq!(catalog_updates, 0, "Ordinary file scans do not invalidate media libraries");
    let counts = recorded_counts.into_iter().collect::<Vec<_>>();
    assert_eq!(counts.len(), 3);
    for (index, count) in counts.iter().take(2).enumerate() {
        let paths = SCAN_BATCH_SIZE * (index + 1);
        assert!((paths - 1..=paths).contains(count), "The repository directory consumes one path slot without increasing the file count");
    }
    assert_eq!(counts[2], SCAN_BATCH_SIZE * 2 + 1);
    state.db.with_conn(|conn| {
        let (records, generations): (i64, i64) = conn.query_row("SELECT COUNT(*),COUNT(DISTINCT last_seen_scan_id) FROM files WHERE last_seen_scan_id IS NOT NULL", [], |row| Ok((row.get(0)?, row.get(1)?)))?;
        assert_eq!(records, (SCAN_BATCH_SIZE * 2 + 2) as i64);
        assert_eq!(generations, 1);
        Ok::<_, plain_libs::rusqlite::Error>(())
    }).unwrap();
    core.stop_core().await;
}


#[tokio::test]
async fn full_volume_scan_persists_history_and_background_preserves_it() {
    let directory = directory_scan_fixture();
    let source = directory.path().join("generated-scan-source");
    std::fs::create_dir_all(source.join("nested")).unwrap();
    std::fs::write(source.join("one.rs"), b"generated source one").unwrap();
    std::fs::write(source.join("nested/two.rs"), b"generated source two").unwrap();
    let source = source.canonicalize().unwrap();
    let core = crate::test_runtime::Core::open(&directory.path().join("core")).unwrap();
    let state = core.runtime_state();
    let catalog = NativeMediaCatalog::new(state.clone());
    state.media_scans.set_defaults(crate::features::files::index_scope::Defaults::default()).unwrap();
    crate::features::services::files::indexing::set_directories(&state.db, &[source.to_str().unwrap().into()]).unwrap();
    catalog.configure_scan_directories(None).unwrap();
    let volume_id = state.db.register_volume(&source).unwrap().unwrap();
    let result = catalog.scan_directory(source.to_str().unwrap()).await.unwrap();
    assert_eq!(result.status, crate::features::services::files::media_scans::Status::Completed);
    assert_eq!(result.processed_files, 2);
    let stored = state.db.volumes().unwrap().into_iter().find(|volume| volume.id == volume_id).unwrap();
    assert_eq!(stored.last_scan_status, Some(crate::infrastructure::db::FileIndexScanStatus::Completed));
    assert_eq!(stored.last_scan_count, Some(2));
    assert_eq!(stored.last_scan_total, Some(2));
    plain_libs::chrono::DateTime::parse_from_rfc3339(stored.last_scan_at.as_deref().unwrap()).unwrap();
    std::fs::write(source.join("three.rs"), b"generated source three").unwrap();
    catalog.scan_directories(vec![source.to_str().unwrap().into()], Purpose::Reconcile).await.unwrap();
    let after = state.db.volumes().unwrap().into_iter().find(|volume| volume.id == volume_id).unwrap();
    assert_eq!(after, stored);
    let updated = catalog.scan_directory(source.to_str().unwrap()).await.unwrap();
    assert_eq!(updated.processed_files, 3);
    let after = state.db.volumes().unwrap().into_iter().find(|volume| volume.id == volume_id).unwrap();
    assert_eq!(after.last_scan_count, Some(3));
    assert_eq!(after.last_scan_total, Some(3));
    core.stop_core().await;
}


#[tokio::test]
async fn configured_scan_walks_each_root_once_and_commits_bounded_batches() {
    use std::sync::{Arc, atomic::{AtomicUsize, Ordering}};
    let directory = directory_scan_fixture();
    let source = directory.path().join("generated-buffered-source");
    std::fs::create_dir(&source).unwrap();
    let ordinary = SCAN_BATCH_SIZE * 2 + 17;
    let documents = SCAN_BATCH_SIZE + 17;
    for index in 0..ordinary { std::fs::write(source.join(format!("source-{index}.rs")), b"generated source").unwrap(); }
    for index in 0..documents { std::fs::write(source.join(format!("document-{index}.txt")), b"generated document").unwrap(); }
    let source = source.canonicalize().unwrap();
    let core = crate::test_runtime::Core::open(&directory.path().join("core")).unwrap();
    let state = core.runtime_state();
    let catalog = NativeMediaCatalog::new(state.clone());
    state.media_scans.set_defaults(crate::features::files::index_scope::Defaults::default()).unwrap();
    crate::features::services::files::indexing::set_directories(&state.db, &[source.to_str().unwrap().into()]).unwrap();
    catalog.configure_scan_directories(None).unwrap();
    use plain_libs::rusqlite::hooks::Action;
    let commits = Arc::new(std::sync::Mutex::new(Vec::new()));
    let observed = commits.clone();
    state.db.with_conn(|conn| {
        conn.execute_batch("CREATE TEMP TABLE enriched(id TEXT);
            CREATE TEMP TRIGGER count_enrichment AFTER UPDATE OF last_seen_scan_id ON files
            WHEN OLD.last_seen_scan_id IS NULL AND NEW.last_seen_scan_id IS NOT NULL
            BEGIN INSERT INTO enriched VALUES (NEW.id); END;").unwrap();
        let paths = Arc::new(AtomicUsize::new(0));
        let metadata = Arc::new(AtomicUsize::new(0));
        let inserted = paths.clone();
        let enriched = metadata.clone();
        conn.update_hook(Some(move |action, _: &str, table: &str, _| {
            match (action, table) {
                (Action::SQLITE_INSERT, "files") => { inserted.fetch_add(1, Ordering::Relaxed); }
                (Action::SQLITE_INSERT, "enriched") => { enriched.fetch_add(1, Ordering::Relaxed); }
                _ => {}
            }
        })).unwrap();
        conn.commit_hook(Some(move || {
            observed.lock().unwrap().push((
                paths.swap(0, Ordering::Relaxed), metadata.swap(0, Ordering::Relaxed),
            ));
            false
        })).unwrap();
    });
    let result = catalog.scan_directory(source.to_str().unwrap()).await.unwrap();
    state.db.with_conn(|conn| {
        conn.commit_hook(None::<fn() -> bool>).unwrap();
        conn.update_hook(None::<fn(Action, &str, &str, i64)>).unwrap();
    });
    let batches = commits.lock().unwrap().clone();
    let path_tail = (ordinary + documents + 1) % SCAN_BATCH_SIZE;
    assert_eq!(batches.iter().map(|&(n, _)| n).filter(|&n| n > 0).collect::<Vec<_>>(),
        [SCAN_BATCH_SIZE, SCAN_BATCH_SIZE, SCAN_BATCH_SIZE, path_tail]);
    assert_eq!(batches.iter().map(|&(_, n)| n).filter(|&n| n > 0).collect::<Vec<_>>(),
        [SCAN_BATCH_SIZE, documents % SCAN_BATCH_SIZE]);
    assert_eq!(catalog.directory_walks.load(Ordering::Relaxed), 1, "one configured scan must not enumerate its root twice");
    assert_eq!(result.status, crate::features::services::files::media_scans::Status::Completed);
    assert_eq!(result.total_files, Some(ordinary + documents));
    assert_eq!(result.processed_files, ordinary + documents);
    let bound = ((ordinary + documents + 1).div_ceil(SCAN_BATCH_SIZE) + documents.div_ceil(SCAN_BATCH_SIZE)) * 2 + 2;
    let actual = batches.len();
    assert!(actual <= bound, "{actual} commits exceed bounded scan batches ({bound})");
    let rows = state.db.with_conn(|conn| conn.query_row("SELECT count(*) FROM files WHERE kind<>'DIRECTORY' AND last_seen_scan_id IS NOT NULL", [], |row| row.get::<_, i64>(0))).unwrap();
    assert_eq!(rows, (ordinary + documents) as i64, "the final partial batch must persist");
    core.stop_core().await;
}

#[cfg(unix)]
#[path = "catalog_scan/volume_boundary.rs"]
mod volume_boundary;

#[cfg(feature = "runtime-media")]
#[tokio::test]
async fn committed_media_paths_advance_index_progress_before_metadata_enrichment() {
    use std::sync::Arc;
    let fixture = directory_scan_fixture();
    let root = fixture.path().join("source");
    std::fs::create_dir(&root).unwrap();
    for index in 0..512 {
        std::fs::write(root.join(format!("generated-{index}.txt")), b"generated document fixture").unwrap();
    }
    let core = crate::test_runtime::Core::open(&fixture.path().join("core")).unwrap();
    let state = core.runtime_state();
    crate::features::services::files::indexing::set_directories(&state.db, &[root.to_str().unwrap().to_owned()]).unwrap();
    let mut catalog = NativeMediaCatalog::new(state.clone());
    catalog.configure_scan_directories(None).unwrap();
    let gate = Arc::new((tokio::sync::Notify::new(), tokio::sync::Semaphore::new(0)));
    catalog.read_gate = Some(gate.clone());
    let worker = tokio::spawn(async move { catalog.scan_directory(root.to_str().unwrap()).await });
    tokio::time::timeout(std::time::Duration::from_secs(5), gate.0.notified()).await.unwrap();
    let progress = state.media_scans.snapshot().unwrap().unwrap();
    let indexed: i64 = state.db.with_conn(|conn| conn.query_row("SELECT count(*) FROM files WHERE indexed=1 AND kind<>'DIRECTORY'", [], |row| row.get(0))).unwrap();
    assert_eq!(indexed, 512);
    assert_eq!(progress.processed_files, 512, "committed media files must not wait for metadata to appear in index progress");
    assert_eq!(progress.total_files, Some(512));
    gate.1.add_permits(512);
    let result = worker.await.unwrap().unwrap();
    assert_eq!(result.status, crate::features::services::files::media_scans::Status::Completed, "{:?}", result.error);
    assert_eq!(result.processed_files, 512, "metadata enrichment must not count files twice");
    core.stop_core().await;
}

#[tokio::test]
async fn bookmarked_sources_follow_access_without_a_manual_volume_index() {
    use plain_libs::serde_json::json;
    let directory = directory_scan_fixture();
    let root = directory.path().join("Granted");
    std::fs::create_dir(&root).unwrap();
    std::fs::write(directory.path().join("outside.txt"), b"outside").unwrap();
    std::fs::write(root.join("document.txt"), b"document").unwrap();
    std::fs::write(
        root.join("track.mp3"),
        include_bytes!("../../../../../../plain-rs/testdata/audio-untagged.mp3"),
    )
    .unwrap();
    let core = crate::test_runtime::Core::open(&directory.path().join("private")).unwrap();
    let state = core.runtime_state();
    state.file_platform.use_sdk_for_test();
    let catalog = NativeMediaCatalog::new(state.clone());
    let (generation, mut requests) = state.host.connect();
    let host = state.host.clone();
    let (access, grants) = tokio::sync::watch::channel(json!([]));
    let replies = tokio::spawn(async move {
        while let Some(request) = requests.recv().await {
            let result = match request["method"].as_str().unwrap() {
                "systemCapabilities" => json!(["MEDIA_SCAN"]),
                "systemMountFacts" => grants.borrow().clone(),
                "systemAccessFacts" => json!({"granted":{"FILES":true}}),
                method => panic!("Unexpected host request: {method}"),
            };
            host.reply(generation, json!({"id":request["id"],"result":result}))
                .unwrap();
        }
    });
    host_connected(state.clone(), generation).await.unwrap();
    let bookmark = state
        .db
        .save_volume_bookmark(None, root.to_str().unwrap(), b"grant")
        .unwrap();
    let facts = json!([{"path":root,"driveType":"INTERNAL_STORAGE","bookmarkId":bookmark.id}]);
    access.send_replace(facts.clone());
    access_changed(state.clone(), generation).await.unwrap();
    state.media_scans.wait_background().await.unwrap();
    for kind in [DataType::Audio, DataType::Doc] {
        assert_eq!(catalog.count(kind).unwrap(), 1, "{kind:?}");
    }
    let scan = state.media_scans.snapshot().unwrap().unwrap().id;
    access_changed(state.clone(), generation).await.unwrap();
    assert_eq!(state.media_scans.snapshot().unwrap().unwrap().id, scan);
    access.send_replace(json!([]));
    access_changed(state.clone(), generation).await.unwrap();
    for kind in [DataType::Audio, DataType::Doc] {
        assert_eq!(catalog.count(kind).unwrap(), 0, "{kind:?}");
    }
    access.send_replace(facts);
    host_connected(state.clone(), generation).await.unwrap();
    state.media_scans.wait_background().await.unwrap();
    assert_eq!(catalog.count(DataType::Doc).unwrap(), 1);
    let volume = state.db.volumes().unwrap().remove(0);
    use crate::infrastructure::db::FileIndexMode;
    assert_eq!(volume.index_mode, FileIndexMode::Unconfigured);
    state
        .db
        .set_volume_index(&volume.id, FileIndexMode::Disabled, &[], &[])
        .unwrap();
    access_changed(state.clone(), generation).await.unwrap();
    assert_eq!(catalog.count(DataType::Doc).unwrap(), 0);
    assert!(state.media_watch.lock().unwrap().is_empty());
    state.host.disconnect(generation);
    replies.await.unwrap();
    core.stop_core().await;
}

#[cfg(feature = "runtime-media")]
#[tokio::test]
async fn marker_events_reconcile_only_the_parent_with_rebuild_rules() {
    use plain_libs::file_events::event::{EventKind, ModifyKind, RemoveKind};
    let directory = directory_scan_fixture();
    let root = directory.path().join("source");
    let project = root.join("project");
    std::fs::create_dir_all(&project).unwrap();
    let file = project.join("report.txt");
    std::fs::write(&file, b"document").unwrap();
    let core = crate::test_runtime::Core::open(&directory.path().join("core")).unwrap();
    let state = core.runtime_state();
    let catalog = NativeMediaCatalog::new(state.clone());
    state.media_scans.set_defaults(Default::default()).unwrap();
    crate::features::services::files::indexing::set_directories(
        &state.db,
        &[root.to_string_lossy().into_owned()],
    )
    .unwrap();
    catalog.configure_scan_directories(None).unwrap();
    let initial = catalog
        .scan_directory(root.to_str().unwrap())
        .await
        .unwrap();
    assert_eq!(catalog.count(DataType::Doc).unwrap(), 1);
    std::fs::write(root.join("unrelated.txt"), b"not reported").unwrap();
    for name in [".nomedia", ".git"] {
        let marker = project.join(name);
        if name == ".git" {
            std::fs::create_dir(&marker).unwrap();
        } else {
            std::fs::write(&marker, b"").unwrap();
        }
        let before = catalog.directory_walks.load(std::sync::atomic::Ordering::Relaxed);
        catalog
            .apply_watch_event(
                plain_libs::file_events::Event::new(EventKind::Modify(ModifyKind::Any))
                    .add_path(marker.clone()),
            )
            .await
            .unwrap();
        assert_eq!(catalog.count(DataType::Doc).unwrap(), 0, "{name}");
        let items = catalog.path_identities(&file).await.unwrap();
        if name == ".git" {
            assert_eq!(catalog.directory_walks.load(std::sync::atomic::Ordering::Relaxed), before);
            assert!(items.is_empty());
            std::fs::remove_dir(&marker).unwrap();
        } else {
            assert_eq!(items.len(), 1);
            assert_eq!(items[0].media_type, DataType::File.kind());
            std::fs::remove_file(&marker).unwrap();
        }
        catalog
            .apply_watch_event(
                plain_libs::file_events::Event::new(EventKind::Remove(RemoveKind::Any))
                    .add_path(marker),
            )
            .await
            .unwrap();
        assert_eq!(catalog.count(DataType::Doc).unwrap(), 1);
        assert_eq!(
            state.media_scans.snapshot().unwrap().unwrap().id,
            initial.id
        );
        assert_eq!(std::fs::read(&file).unwrap(), b"document");
    }
    let before = catalog.directory_walks.load(std::sync::atomic::Ordering::Relaxed);
    std::fs::remove_dir_all(&project).unwrap();
    for name in [".nomedia", ".git"] {
        catalog.apply_watch_event(
            plain_libs::file_events::Event::new(EventKind::Remove(RemoveKind::Any))
                .add_path(project.join(name)),
        ).await.unwrap();
        assert!(catalog.path_identities(&file).await.unwrap().is_empty());
    }
    assert_eq!(catalog.directory_walks.load(std::sync::atomic::Ordering::Relaxed), before);
    core.stop_core().await;
}

#[cfg(all(unix, feature = "runtime-media"))]
#[tokio::test]
async fn rebuild_does_not_reconcile_a_redirected_root_outside_the_scope() {
    let directory = directory_scan_fixture();
    let selected = directory.path().join("selected");
    let outside = directory.path().join("outside");
    std::fs::create_dir(&selected).unwrap();
    std::fs::create_dir(&outside).unwrap();
    let file = outside.join("keep.txt");
    std::fs::write(&file, b"keep").unwrap();
    let core = crate::test_runtime::Core::open(&directory.path().join("core")).unwrap();
    let state = core.runtime_state();
    let catalog = NativeMediaCatalog::new(state.clone());
    state.media_scans.set_defaults(Default::default()).unwrap();
    let id = state
        .db
        .record_file_paths(&[file.to_string_lossy().into_owned()], None)
        .unwrap()[0]
        .id
        .clone();
    crate::features::services::files::indexing::set_directories(
        &state.db,
        &[selected.to_string_lossy().into_owned()],
    )
    .unwrap();
    catalog.configure_scan_directories(None).unwrap();
    let volume_id = state.db.register_volume(&selected).unwrap().unwrap();
    std::fs::remove_dir(&selected).unwrap();
    std::os::unix::fs::symlink(&outside, &selected).unwrap();
    catalog
        .start_volume_scan(Some(&volume_id))
        .unwrap()
        .unwrap();
    state.media_scans.wait_volume(&volume_id).await.unwrap();
    assert!(state.db.file(&id).unwrap().is_some());
    let volume = state
        .db
        .volumes()
        .unwrap()
        .into_iter()
        .find(|v| v.id == volume_id)
        .unwrap();
    assert_eq!(
        volume.last_scan_status,
        Some(crate::infrastructure::db::FileIndexScanStatus::Failed)
    );
    assert_eq!(volume.last_scan_total, None);
    assert_eq!(
        state.media_scans.snapshot().unwrap().unwrap().status,
        crate::features::services::files::media_scans::Status::Failed
    );
    core.stop_core().await;
}

#[tokio::test]
async fn reconciliation_preserves_documents_uploaded_after_directory_walk() {
    let directory = directory_scan_fixture();
    let root = directory.path().join("source");
    std::fs::create_dir(&root).unwrap();
    let root = root.canonicalize().unwrap();
    for name in ["generated-one.txt", "generated-two.txt"] {
        std::fs::write(root.join(name), b"generated document").unwrap();
    }
    let core = crate::test_runtime::Core::open(&directory.path().join("core")).unwrap();
    let state = core.runtime_state();
    let mut catalog = NativeMediaCatalog::new(state.clone());
    let gate = std::sync::Arc::new((tokio::sync::Notify::new(), tokio::sync::Semaphore::new(0)));
    catalog.read_gate = Some(gate.clone());
    let worker = tokio::spawn({
        let catalog = catalog.clone();
        let source = root.to_str().unwrap().to_owned();
        async move { catalog.scan_directories(vec![source], Purpose::Reconcile).await }
    });
    tokio::time::timeout(std::time::Duration::from_secs(5), gate.0.notified()).await.unwrap();
    let path = root.join("generated-three.md");
    std::fs::write(&path, b"uploaded document").unwrap();
    catalog.scan_completed_files(plain_libs::serde_json::json!({"paths": [path]})).await.unwrap();
    let count = || crate::features::services::files::media_catalog::count(
        &state.db, &state.prefs, DataType::Doc, "text:generated"
    ).unwrap();
    let id = catalog.by_path(DataType::Doc, path.to_str().unwrap()).unwrap().unwrap().id;
    assert_eq!(count(), 3);
    gate.1.add_permits(2);
    worker.await.unwrap().unwrap();
    assert_eq!(count(), 3, "the scan discarded a later upload");
    assert_eq!(catalog.by_path(DataType::Doc, path.to_str().unwrap()).unwrap().unwrap().id, id);
    core.stop_core().await;
}

#[tokio::test]
async fn watch_burst_replaced_file_does_not_scan_siblings() {
    use plain_libs::file_events::event::{EventKind, RemoveKind};
    let directory = directory_scan_fixture();
    let source = directory.path().join("source");
    std::fs::create_dir(&source).unwrap();
    let file = source.join("replaced.txt");
    let sibling = source.join("sibling.txt");
    std::fs::write(&file, b"new").unwrap();
    std::fs::write(&sibling, b"other").unwrap();
    let core = crate::test_runtime::Core::open(&directory.path().join("core")).unwrap();
    let catalog = NativeMediaCatalog::new(core.runtime_state());
    catalog
        .apply_watch_event(
            plain_libs::file_events::Event::new(EventKind::Remove(RemoveKind::File))
                .add_path(file.clone()),
        )
        .await
        .unwrap();
    assert_eq!(
        catalog
            .directory_walks
            .load(std::sync::atomic::Ordering::Relaxed),
        0
    );
    assert!(catalog.path_identities(&sibling).await.unwrap().is_empty());
    assert_eq!(catalog.path_identities(&file).await.unwrap().len(), 1);
    core.stop_core().await;
}

#[cfg(feature = "runtime-media")]
#[tokio::test]
async fn watched_subtree_removed_after_resolution_does_not_fail_other_roots() {
    let fixture = directory_scan_fixture();
    let root = fixture.path().join("source");
    let gone = root.join("vanishing");
    let kept = root.join("kept");
    std::fs::create_dir_all(&gone).unwrap();
    std::fs::create_dir(&kept).unwrap();
    let old = gone.join("old.txt");
    let new = kept.join("new.txt");
    std::fs::write(&old, b"old").unwrap();
    let core = crate::test_runtime::Core::open(&fixture.path().join("core")).unwrap();
    let mut catalog = NativeMediaCatalog::new(core.runtime_state());
    crate::features::services::files::indexing::set_directories(
        &catalog.state.db,
        &[root.to_string_lossy().into_owned()],
    )
    .unwrap();
    catalog.configure_scan_directories(None).unwrap();
    catalog.scan_directory(root.to_str().unwrap()).await.unwrap();
    assert_eq!(catalog.path_identities(&old).await.unwrap().len(), 1);
    std::fs::write(&new, b"new").unwrap();
    catalog.before_scan_path = Some(|path| {
        if path.ends_with("vanishing") {
            std::fs::remove_dir_all(path).unwrap();
        }
    });
    let event = plain_libs::file_events::Event::new(plain_libs::file_events::EventKind::Other)
        .add_path(gone)
        .add_path(kept);
    catalog.apply_watch_event(event).await.unwrap();
    assert!(catalog.path_identities(&old).await.unwrap().is_empty());
    assert_eq!(catalog.path_identities(&new).await.unwrap().len(), 1);
    assert_eq!(catalog.directory_walks.load(std::sync::atomic::Ordering::Relaxed), 3);
    core.stop_core().await;
}

#[cfg(feature = "runtime-media")]
#[tokio::test]
async fn vanished_scan_entry_does_not_abort_its_siblings() {
    let fixture = directory_scan_fixture();
    let root = fixture.path().join("source");
    std::fs::create_dir(&root).unwrap();
    let gone = root.join("gone.txt");
    let kept = root.join("kept.txt");
    std::fs::write(&gone, b"old").unwrap();
    let core = crate::test_runtime::Core::open(&fixture.path().join("core")).unwrap();
    let mut catalog = NativeMediaCatalog::new(core.runtime_state());
    catalog.scan_directory(root.to_str().unwrap()).await.unwrap();
    assert_eq!(catalog.path_identities(&gone).await.unwrap().len(), 1);
    std::fs::write(&kept, b"new").unwrap();
    catalog.before_scan_path = Some(|path| {
        if path.ends_with("gone.txt") {
            std::fs::remove_file(path).unwrap();
        }
    });
    let result = catalog.scan_directory(root.to_str().unwrap()).await.unwrap();
    assert_eq!(result.error, None);
    assert!(catalog.path_identities(&gone).await.unwrap().is_empty());
    assert_eq!(catalog.path_identities(&kept).await.unwrap().len(), 1);
    core.stop_core().await;
}

#[cfg(feature = "runtime-media")]
#[tokio::test]
async fn vanished_scan_batch_member_keeps_the_other_metadata_paths_aligned() {
    let fixture = directory_scan_fixture();
    let core = crate::test_runtime::Core::open(&fixture.path().join("core")).unwrap();
    let catalog = NativeMediaCatalog::new(core.runtime_state());
    let paths = ["first.png", "gone.png", "last.png"].map(|name| {
        let path = fixture.path().join(name);
        std::fs::write(&path, b"fixture").unwrap();
        (path.to_string_lossy().into_owned(), crate::infrastructure::db::FileKind::Image)
    });
    std::fs::remove_file(&paths[1].0).unwrap();
    let mut queue = Vec::new();
    catalog.persist_scan_paths(&paths, "fixture", &mut Default::default(), &mut queue).unwrap();
    assert_eq!(queue.len(), 2);
    for ((id, kind, path), index) in queue.iter().zip([0, 2]) {
        assert_eq!(*kind, DataType::Image);
        assert_eq!(*path, std::path::Path::new(&paths[index].0));
        assert_eq!(catalog.path_identities(path).await.unwrap()[0].file_id, *id);
    }
    assert!(catalog.state.db.record_file_paths(&[paths[1].0.clone()], None).is_err());
    core.stop_core().await;
}

#[cfg(feature = "runtime-media")]
#[tokio::test]
async fn image_deleted_during_metadata_is_removed_without_failing_reconciliation() {
    let directory = directory_scan_fixture();
    let root = directory.path().join("files");
    std::fs::create_dir(&root).unwrap();
    let image = root.join("removed.png");
    let sibling = root.join("kept.txt");
    std::fs::write(&image, b"image").unwrap();
    std::fs::write(&sibling, b"document").unwrap();
    let core = crate::test_runtime::Core::open(&directory.path().join("core")).unwrap();
    let mut catalog = NativeMediaCatalog::new(core.runtime_state());
    crate::features::services::files::indexing::set_directories(
        &catalog.state.db,
        &[root.to_string_lossy().into_owned()],
    )
    .unwrap();
    catalog.configure_scan_directories(None).unwrap();
    let gate = std::sync::Arc::new((tokio::sync::Notify::new(), tokio::sync::Semaphore::new(0)));
    catalog.read_gate = Some(gate.clone());
    let worker = tokio::spawn({
        let catalog = catalog.clone();
        async move {
            let event = plain_libs::file_events::Event::new(plain_libs::file_events::event::EventKind::Other);
            catalog.apply_watch_event(event.add_path(root)).await
        }
    });
    tokio::time::timeout(std::time::Duration::from_secs(5), gate.0.notified())
        .await
        .unwrap();
    assert_eq!(catalog.path_identities(&image).await.unwrap().len(), 1);
    std::fs::remove_file(&image).unwrap();
    gate.1.add_permits(2);
    worker.await.unwrap().unwrap();
    assert!(catalog.path_identities(&image).await.unwrap().is_empty());
    assert_eq!(catalog.path_identities(&sibling).await.unwrap().len(), 1);
    core.stop_core().await;
}

#[tokio::test]
async fn watcher_updates_images_before_reconciliation_finishes() {
    use plain_libs::file_events::{Event, EventKind, event::RemoveKind};
    let directory = directory_scan_fixture();
    let root = directory.path().join("files");
    std::fs::create_dir(&root).unwrap();
    let old = root.join("old.png");
    let new = root.join("new.png");
    std::fs::write(&old, b"old").unwrap();
    let core = crate::test_runtime::Core::open(&directory.path().join("core")).unwrap();
    let mut catalog = NativeMediaCatalog::new(core.runtime_state());
    crate::features::services::files::indexing::set_directories(
        &catalog.state.db,
        &[root.to_string_lossy().into_owned()],
    )
    .unwrap();
    catalog.configure_scan_directories(None).unwrap();
    let gate = std::sync::Arc::new((tokio::sync::Notify::new(), tokio::sync::Semaphore::new(0)));
    catalog.read_gate = Some(gate.clone());
    let scan = tokio::spawn({
        let catalog = catalog.clone();
        async move {
            catalog
                .apply_watch_event(Event::new(EventKind::Other).add_path(root))
                .await
        }
    });
    tokio::time::timeout(std::time::Duration::from_secs(5), gate.0.notified())
        .await
        .unwrap();
    assert_eq!(catalog.path_identities(&old).await.unwrap().len(), 1);
    std::fs::write(&new, b"new").unwrap();
    std::fs::remove_file(&old).unwrap();
    let updates = async {
        catalog
            .apply_watch_event(
                Event::new(EventKind::Modify(
                    plain_libs::file_events::event::ModifyKind::Any,
                ))
                .add_path(new.clone()),
            )
            .await
            .unwrap();
        catalog
            .apply_watch_event(
                Event::new(EventKind::Remove(RemoveKind::File)).add_path(old.clone()),
            )
            .await
            .unwrap();
    };
    tokio::time::timeout(std::time::Duration::from_secs(5), updates)
        .await
        .expect("file updates waited for the blocked scan");
    assert_eq!(catalog.path_identities(&new).await.unwrap().len(), 1);
    assert!(catalog.path_identities(&old).await.unwrap().is_empty());
    assert!(!scan.is_finished());
    assert_eq!(catalog.directory_walks.load(std::sync::atomic::Ordering::Relaxed), 1);
    gate.1.add_permits(1);
    scan.await.unwrap().unwrap();
    assert_eq!(catalog.directory_walks.load(std::sync::atomic::Ordering::Relaxed), 1);
    assert!(catalog.path_identities(&old).await.unwrap().is_empty());
    assert_eq!(catalog.path_identities(&new).await.unwrap().len(), 1);
    core.stop_core().await;
}

#[tokio::test]
async fn late_scan_metadata_cannot_recreate_a_deleted_image() {
    let directory = directory_scan_fixture();
    let image = directory.path().join("deleted.png");
    std::fs::write(&image, b"image").unwrap();
    let core = crate::test_runtime::Core::open(&directory.path().join("core")).unwrap();
    let catalog = NativeMediaCatalog::new(core.runtime_state());
    catalog
        .scan_file(DataType::Image, image.to_str().unwrap())
        .await
        .unwrap();
    let read = catalog
        .read_file(DataType::Image, image.to_str().unwrap())
        .await
        .unwrap();
    std::fs::remove_file(&image).unwrap();
    let kind = plain_libs::file_events::EventKind::Remove(
        plain_libs::file_events::event::RemoveKind::File,
    );
    catalog
        .apply_watch_event(plain_libs::file_events::Event::new(kind).add_path(image.clone()))
        .await
        .unwrap();
    assert!(catalog.path_identities(&image).await.unwrap().is_empty());
    catalog
        .persist_scan_metadata(&[read], None, "scan")
        .unwrap();
    assert!(catalog.path_identities(&image).await.unwrap().is_empty());
    core.stop_core().await;
}

#[tokio::test]
async fn directory_scan_keeps_the_probed_type_for_audio_only_mp4() {
    let directory = directory_scan_fixture();
    let root = directory.path().join("files");
    std::fs::create_dir(&root).unwrap();
    let path = root.join("audio.mp4");
    std::fs::copy(
        concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/testdata/upstream/lofty/assets/minimal/m4a_codec_aac.m4a"
        ),
        &path,
    )
    .unwrap();
    let core = crate::test_runtime::Core::open(&directory.path().join("core")).unwrap();
    let catalog = NativeMediaCatalog::new(core.runtime_state());
    catalog
        .scan_directory(root.to_str().unwrap())
        .await
        .unwrap();
    assert!(
        catalog
            .by_path(DataType::Audio, path.to_str().unwrap())
            .unwrap()
            .is_some()
    );
    core.stop_core().await;
}
