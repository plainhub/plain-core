use super::*;

fn seed(db: &Db, path: &Path) -> String {
    seed_kind(db, path, DataType::Doc)
}

fn seed_kind(db: &Db, path: &Path, kind: DataType) -> String {
    db.record_media_files(&[crate::infrastructure::db::MediaFileMetadata {
        album: String::new(),
        album_artist: String::new(),

        data_type: kind,
        path: path.to_string_lossy().into_owned(),
        title: "document".into(),
        artist: String::new(),
        bucket_id: path.parent().unwrap().to_string_lossy().into_owned(),
        size_bytes: 8,
        duration_ms: 0,
        width: 0,
        height: 0,
        rotation: 0,
        taken_at: None,
        created_at: "2026-01-01T00:00:00Z".into(),
        updated_at: "2026-01-01T00:00:00Z".into(),
    }])
    .unwrap()[0]
        .id
        .clone()
}

#[cfg(feature = "runtime-media")]
fn scans() -> Arc<super::super::media_scans::MediaScans> {
    Arc::new(super::super::media_scans::MediaScans::new(
        tokio::sync::broadcast::channel(8).0,
        std::env::temp_dir().join("plain-media-scan-cache"),
    ))
}

#[test]
fn native_move_runs_one_commit_after_the_physical_move_and_preserves_collisions() {
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let _runtime = runtime.enter();
    let directory = plain_libs::temporary::tempdir().unwrap();
    let source_dir = directory.path().join("source");
    let target = directory.path().join("target");
    std::fs::create_dir(&source_dir).unwrap();
    std::fs::create_dir(&target).unwrap();
    let source = source_dir.join("note.txt");
    std::fs::write(&source, b"document").unwrap();
    std::fs::write(target.join("note.txt"), b"keep original").unwrap();
    let db = Db::open(&directory.path().join("plain.db")).unwrap();
    let id = seed(&db, &source);
    let operation = Operation {
        kind: DataType::Doc,
        action: Action::Move,
        ids: vec![id.clone()],
        backend: Backend::Files {
            trash: None,
            from_trash: false,
            destination: target.to_string_lossy().into_owned(),
            #[cfg(feature = "runtime-media")]
            scans: scans(),
        },
    };
    let count = std::sync::atomic::AtomicUsize::new(0);
    operation
        .complete(&db, |outcome| {
            count.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            assert_eq!(outcome.successful.len(), 1);
            assert!(!source.exists());
            assert_eq!(
                std::fs::read(target.join("note (1).txt")).unwrap(),
                b"document"
            );
            assert_eq!(
                db.with_conn(|connection| connection.query_row(
                    "SELECT path FROM file_catalog WHERE id=?1",
                    [&id],
                    |row| row.get::<_, String>(0)
                ))
                .unwrap(),
                source
                    .parent()
                    .unwrap()
                    .canonicalize()
                    .unwrap()
                    .join(source.file_name().unwrap())
                    .to_string_lossy()
            );
            crate::features::media::actions::cleanup(
                &db,
                DataType::Doc,
                Action::Move,
                &outcome.successful,
            )?;
            Ok(())
        })
        .unwrap();
    assert_eq!(count.load(std::sync::atomic::Ordering::SeqCst), 1);
    assert_eq!(
        std::fs::read(target.join("note.txt")).unwrap(),
        b"keep original"
    );
    assert_eq!(
        db.with_conn(|connection| connection.query_row(
            "SELECT path FROM file_catalog WHERE id=?1",
            [&id],
            |row| row.get::<_, String>(0)
        ))
        .unwrap(),
        target
            .join("note (1).txt")
            .canonicalize()
            .unwrap()
            .to_string_lossy()
    );
}

#[cfg(feature = "runtime-media")]
#[test]
fn a_closed_scanner_refuses_physical_work_and_commit() {
    let directory = plain_libs::temporary::tempdir().unwrap();
    let path = directory.path().join("note.txt");
    std::fs::write(&path, b"document").unwrap();
    let db = Db::open(&directory.path().join("plain.db")).unwrap();
    let id = seed(&db, &path);
    let scans = scans();
    scans.close().unwrap();
    let operation = Operation {
        kind: DataType::Doc,
        action: Action::Delete,
        ids: vec![id],
        backend: Backend::Files {
            trash: None,
            from_trash: false,
            destination: String::new(),
            scans,
        },
    };
    assert!(
        operation
            .complete(&db, |_| -> DomainResult<()> {
                panic!("closed core must not commit")
            })
            .is_err()
    );
    assert!(path.exists());
}

#[test]
fn invalid_provider_receipts_never_reach_shared_cleanup() {
    let directory = plain_libs::temporary::tempdir().unwrap();
    let db = Db::open(&directory.path().join("plain.db")).unwrap();
    let operation = Operation {
        kind: DataType::Doc,
        action: Action::Delete,
        ids: vec!["requested".into()],
        backend: Backend::Provider(Outcome {
            successful: vec![Item {
                id: "other".into(),
                path: "/other".into(),
                destination_path: String::new(),
                destination_id: None,
            }],
            failed_ids: Vec::new(),
        }),
    };
    assert!(
        operation
            .complete(&db, |_| -> DomainResult<()> {
                panic!("invalid receipt must not commit")
            })
            .is_err()
    );
}

#[tokio::test]
async fn physical_failure_preserves_queue_and_tag_references_for_only_the_failed_row() {
    let directory = plain_libs::temporary::tempdir().unwrap();
    let db = std::sync::Arc::new(Db::open(&directory.path().join("plain.db")).unwrap());
    let good_path = directory.path().join("good.wav");
    let bad_path = directory.path().join("missing.wav");
    for path in [&good_path, &bad_path] {
        std::fs::write(path, b"document").unwrap();
    }
    let good = seed_kind(&db, &good_path, DataType::Audio);
    let bad = seed_kind(&db, &bad_path, DataType::Audio);
    let trash = Trash::new(db.clone());
    let stored = trash.trash_paths([&good_path, &bad_path].into_iter()
        .map(|path| path.to_string_lossy().into_owned()).collect()).await.unwrap();
    std::fs::remove_file(&stored[1]).unwrap();
    db.with_conn(|connection| -> plain_libs::rusqlite::Result<()> {
        connection.execute_batch("INSERT INTO tags(id,name,type,created_at,updated_at) VALUES('audio','audio','AUDIO','now','now'),('video','video','VIDEO','now','now');")?;
        for (index, id) in [&good, &bad].into_iter().enumerate() {
            connection.execute("INSERT INTO audio_queue_items(file_id,sort_order) VALUES(?1,?2)", plain_libs::rusqlite::params![id,index as i64])?;
            connection.execute("INSERT INTO tag_relations(tag_id,target_key,created_at) VALUES('audio',?1,'now'),('video',?1,'now')", [id])?;
        }
        Ok(())
    }).unwrap();
    let operation = Operation {
        kind: DataType::Audio,
        action: Action::Delete,
        ids: vec![good.clone(), bad.clone()],
        backend: Backend::Files {
            trash: Some(trash),
            from_trash: true,
            destination: String::new(),
            #[cfg(feature = "runtime-media")]
            scans: scans(),
        },
    };
    let operation_db = db.clone();
    let outcome = tokio::task::spawn_blocking(move || operation.complete(&operation_db, |outcome| {
        crate::features::media::actions::cleanup(&operation_db, DataType::Audio, Action::Delete, &outcome.successful)?;
        Ok(outcome)
    })).await.unwrap().unwrap();
    assert_eq!(outcome.successful.len(), 1);
    assert_eq!(outcome.failed_ids, vec![bad.clone()]);
    assert!(!Path::new(&stored[0]).exists());
    db.with_conn(|connection| -> plain_libs::rusqlite::Result<()> {
        assert_eq!(
            connection.query_row("SELECT file_id FROM audio_queue_items", [], |row| row
                .get::<_, String>(0))?,
            bad
        );
        assert_eq!(
            connection.query_row(
                "SELECT count(*) FROM tag_relations JOIN tags ON tags.id=tag_id WHERE type='AUDIO'",
                [],
                |row| row.get::<_, i64>(0)
            )?,
            1
        );
        assert_eq!(
            connection.query_row(
                "SELECT count(*) FROM tag_relations JOIN tags ON tags.id=tag_id WHERE type='VIDEO'",
                [],
                |row| row.get::<_, i64>(0)
            )?,
            2
        );
        Ok(())
    })
    .unwrap();
}

#[test]
fn wrong_media_type_and_corrupt_catalog_rows_never_delete_source_files() {
    let directory = plain_libs::temporary::tempdir().unwrap();
    let db = Db::open(&directory.path().join("plain.db")).unwrap();
    let path = directory.path().join("note.txt");
    std::fs::write(&path, b"document").unwrap();
    let id = seed(&db, &path);
    db.with_conn(|c| c.execute_batch("WITH RECURSIVE n(i) AS (VALUES(1) UNION ALL SELECT i+1 FROM n WHERE i<4096)
        INSERT INTO files(id,volume_id,path,file_name,kind,updated_at)
        SELECT 'x'||i,volumes.id,'other/'||i,'x','AUDIO','t' FROM n CROSS JOIN volumes")).unwrap();
    let steps = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let observed = steps.clone();
    db.with_conn(|c| c.progress_handler(1, Some(move || {
        observed.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        false
    }))).unwrap();
    let outcome = files(
        &db,
        DataType::Audio,
        Action::Delete,
        &[id.clone()],
        false,
        "",
        None,
    )
    .unwrap();
    db.with_conn(|c| c.progress_handler(0, None::<fn() -> bool>)).unwrap();
    let steps = steps.load(std::sync::atomic::Ordering::Relaxed);
    eprintln!("Media VM steps: {steps}");
    assert!(steps < 1000, "VM steps: {steps}");
    assert_eq!(outcome.failed_ids, vec![id.clone()]);
    assert!(path.exists());
    db.with_conn(|connection| -> plain_libs::rusqlite::Result<()> {
        assert!(
            connection
                .execute("UPDATE files SET path=X'FF' WHERE id=?1", [&id])
                .is_err()
        );
        Ok(())
    })
    .unwrap();
    assert!(
        db.media_file_by_path(DataType::Doc, path.to_str().unwrap())
            .unwrap()
            .is_some()
    );
    assert!(path.exists());
}

#[tokio::test]
async fn native_media_move_is_declared_without_a_host_exchange() {
    let host = Host::default();
    assert!(capability_list(&host).await.unwrap().contains(&Capability::MediaMove));
}

fn files_operation(kind: DataType, ids: Vec<String>, destination: &Path) -> Operation {
    Operation {
        kind,
        action: Action::Move,
        ids,
        backend: Backend::Files {
            trash: None,
            from_trash: false,
            destination: destination.to_string_lossy().into_owned(),
            #[cfg(feature = "runtime-media")]
            scans: scans(),
        },
    }
}

fn catalog_path(db: &Db, id: &str) -> String {
    db.with_conn(|connection| {
        connection.query_row("SELECT path FROM file_catalog WHERE id=?1", [id], |row| {
            row.get::<_, String>(0)
        })
    })
    .unwrap()
}

#[test]
fn native_move_into_the_current_folder_succeeds_as_a_no_op_and_commits_the_unchanged_path() {
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let _runtime = runtime.enter();
    let directory = plain_libs::temporary::tempdir().unwrap();
    let source_dir = directory.path().join("source");
    std::fs::create_dir(&source_dir).unwrap();
    let source = source_dir.join("note.txt");
    std::fs::write(&source, b"document").unwrap();
    let db = Db::open(&directory.path().join("plain.db")).unwrap();
    let id = seed(&db, &source);
    let before = catalog_path(&db, &id);
    let modified = std::fs::metadata(&source).unwrap().modified().unwrap();
    // Same folder spelled differently (trailing separator and a "." component).
    let destination = PathBuf::from(format!("{}/", source_dir.display()));
    let outcome = files_operation(DataType::Doc, vec![id.clone()], &destination)
        .complete(&db, |outcome| {
            crate::features::media::actions::cleanup(&db, DataType::Doc, Action::Move, &outcome.successful)?;
            Ok(outcome)
        })
        .unwrap();
    assert!(outcome.failed_ids.is_empty());
    assert_eq!(outcome.successful.len(), 1);
    assert_eq!(outcome.successful[0].id, id);
    assert_eq!(outcome.successful[0].destination_path, outcome.successful[0].path);
    assert_eq!(std::fs::read(&source).unwrap(), b"document");
    assert_eq!(std::fs::metadata(&source).unwrap().modified().unwrap(), modified);
    assert!(!source_dir.join("note (1).txt").exists());
    assert_eq!(std::fs::read_dir(&source_dir).unwrap().count(), 1);
    assert_eq!(catalog_path(&db, &id), before);
}

#[test]
fn native_move_into_another_folder_still_deduplicates_colliding_names() {
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let _runtime = runtime.enter();
    let directory = plain_libs::temporary::tempdir().unwrap();
    let source_dir = directory.path().join("source");
    let target = directory.path().join("target");
    std::fs::create_dir(&source_dir).unwrap();
    std::fs::create_dir(&target).unwrap();
    let source = source_dir.join("note.txt");
    std::fs::write(&source, b"document").unwrap();
    std::fs::write(target.join("note.txt"), b"keep original").unwrap();
    let db = Db::open(&directory.path().join("plain.db")).unwrap();
    let id = seed(&db, &source);
    let outcome = files_operation(DataType::Doc, vec![id.clone()], &target)
        .complete(&db, |outcome| {
            crate::features::media::actions::cleanup(&db, DataType::Doc, Action::Move, &outcome.successful)?;
            Ok(outcome)
        })
        .unwrap();
    assert!(outcome.failed_ids.is_empty());
    assert_eq!(outcome.successful.len(), 1);
    assert!(!source.exists());
    assert_eq!(std::fs::read(target.join("note.txt")).unwrap(), b"keep original");
    assert_eq!(std::fs::read(target.join("note (1).txt")).unwrap(), b"document");
    assert_eq!(
        catalog_path(&db, &id),
        target.join("note (1).txt").canonicalize().unwrap().to_string_lossy()
    );
}
