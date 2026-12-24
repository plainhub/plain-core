//! The event→catalog mapping a media watcher depends on. Exercised without a
//! real watcher: what matters is which filesystem change turns into which
//! catalog operation.

use super::*;
use plain_libs::file_events::event::{RemoveKind, RenameMode};

#[cfg(target_os = "macos")]
#[test]
fn new_files_reach_the_index_queue_according_to_the_configured_scope() {
    use crate::infrastructure::db::{FileIndexMode, VolumeRow};
    use plain_libs::file_events::event::CreateKind;

    let scope = Scope::new(
        vec![VolumeRow {
            id: "test-volume".into(),
            identity: "test-volume".into(),
            path: "/".into(),
            alias: String::new(),
            index_mode: FileIndexMode::Allowlist,
            included_dirs: vec!["Users/plain-index-fixture".into()],
            excluded_dirs: Vec::new(),
            is_available: true,
            last_scan_at: None,
            last_scan_status: None,
            last_scan_count: None,
            last_scan_total: None,
        }],
        Path::new("/test-data"),
        Path::new("/test-cache"),
        &["/Users/plain-index-fixture/Excluded".into()],
        Default::default(),
    );
    let queue = EventQueue::default();
    let home = Path::new("/Users/plain-index-fixture");
    for directory in [
        "Downloads",
        "Documents",
        "Desktop",
        "Music",
        "Library/Mobile Documents/com~apple~CloudDocs",
        "Pictures/Photo Booth Library",
        "Movies/Editing.imovielibrary",
    ] {
        let event = Event::new(EventKind::Create(CreateKind::File))
            .add_path(home.join(directory).join("new.txt"));
        queue.enqueue(Some(&scope), event.clone()).unwrap();
        assert_eq!(queue.take().pop_front().expect(directory), event);
    }
    let excluded = Event::new(EventKind::Create(CreateKind::File))
        .add_path(home.join("Excluded/new.txt"));
    queue.enqueue(Some(&scope), excluded).unwrap();
    assert!(queue.take().is_empty());
}

fn watch_directory_fixture() -> plain_libs::temporary::TempDir {
    let home = std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).unwrap();
    plain_libs::temporary::Builder::new()
        .prefix("media-watch-")
        .tempdir_in(home)
        .unwrap()
}

#[test]
#[cfg(target_os = "linux")]
fn read_events_and_incomplete_writes_do_not_enter_the_reconciliation_queue() {
    use plain_libs::file_events::event::{AccessKind, AccessMode, CreateKind, DataChange};
    let queue = EventQueue::default();
    for kind in [
        EventKind::Access(AccessKind::Open(AccessMode::Read)),
        EventKind::Access(AccessKind::Close(AccessMode::Read)),
        EventKind::Create(CreateKind::File),
        EventKind::Modify(ModifyKind::Data(DataChange::Any)),
    ] {
        queue
            .enqueue(None, Event::new(kind).add_path("/owned/file".into()))
            .unwrap();
        assert!(queue.take().is_empty());
    }
    queue
        .enqueue(
            None,
            Event::new(EventKind::Access(AccessKind::Close(AccessMode::Write)))
                .add_path("/owned/file".into()),
        )
        .unwrap();
    assert_eq!(
        queue.take().pop_front().unwrap().kind,
        EventKind::Modify(ModifyKind::Any)
    );
    assert!(queue.take().is_empty());
}

#[derive(Default)]
struct DeniedWatcher {
    denied: std::path::PathBuf,
    calls: Vec<std::path::PathBuf>,
}
impl Watcher for DeniedWatcher {
    fn new<F: plain_libs::file_events::EventHandler>(
        _: F,
    ) -> plain_libs::file_events::Result<Self> {
        Ok(Self::default())
    }
    fn watch(&mut self, path: &Path, _: RecursiveMode) -> plain_libs::file_events::Result<()> {
        self.calls.push(path.to_owned());
        if path == self.denied {
            return Err(plain_libs::file_events::Error::io(
                std::io::ErrorKind::PermissionDenied.into(),
            ));
        }
        Ok(())
    }
    fn unwatch(&mut self, _: &Path) -> plain_libs::file_events::Result<()> {
        Ok(())
    }
}

#[test]
#[cfg(target_os = "linux")]
fn an_inaccessible_watch_descendant_is_skipped_before_descending() {
    let directory = watch_directory_fixture();
    let denied = directory.path().join("denied");
    let nested = denied.join("nested");
    let readable = directory.path().join("readable");
    std::fs::create_dir_all(&nested).unwrap();
    std::fs::create_dir(&readable).unwrap();
    let mut watcher = DeniedWatcher {
        denied: denied.clone(),
        ..Default::default()
    };
    let mut watched = std::collections::BTreeSet::new();
    let (_, stopped) = tokio::sync::watch::channel(false);
    watch_tree(&mut watcher, &mut watched, directory.path(), None, &stopped).unwrap();
    assert!(watched.contains(directory.path()));
    assert!(watched.contains(&readable));
    assert!(!watched.contains(&denied));
    assert!(!watcher.calls.contains(&nested));
    assert_eq!(
        watcher.calls.iter().filter(|path| *path == &denied).count(),
        1
    );
}

#[test]
fn a_new_media_file_is_indexed() {
    let dir = plain_libs::temporary::tempdir().unwrap();
    let path = dir.path().join("clip.mp4");
    std::fs::write(&path, b"x").unwrap();
    assert_eq!(
        effect_for(
            &path,
            &EventKind::Create(plain_libs::file_events::event::CreateKind::File),
            false
        ),
        Effect::Index
    );
}

#[test]
fn a_changed_media_file_is_reindexed() {
    let dir = plain_libs::temporary::tempdir().unwrap();
    let path = dir.path().join("song.mp3");
    std::fs::write(&path, b"x").unwrap();
    assert_eq!(
        effect_for(
            &path,
            &EventKind::Modify(plain_libs::file_events::event::ModifyKind::Any),
            false
        ),
        Effect::Index
    );
}

#[test]
fn ordinary_files_are_catalogued_without_media_probes() {
    let dir = plain_libs::temporary::tempdir().unwrap();
    for name in ["notes.txt.bak.tmp", "archive.zip"] {
        let path = dir.path().join(name);
        std::fs::write(&path, b"x").unwrap();
        assert_eq!(
            effect_for(
                &path,
                &EventKind::Create(plain_libs::file_events::event::CreateKind::File),
                false
            ),
            Effect::Index,
            "{name} must be searchable"
        );
    }
}

#[test]
fn dotfiles_are_indexed_and_a_nomedia_marker_rescans() {
    let dir = plain_libs::temporary::tempdir().unwrap();
    let hidden = dir.path().join(".hidden.mp4");
    std::fs::write(&hidden, b"x").unwrap();
    assert_eq!(
        effect_for(
            &hidden,
            &EventKind::Create(plain_libs::file_events::event::CreateKind::File),
            false
        ),
        Effect::Index
    );
    assert_eq!(
        effect_for(
            &dir.path().join(".nomedia"),
            &EventKind::Create(plain_libs::file_events::event::CreateKind::File),
            false
        ),
        Effect::RescanSubtree,
        "a marker changes what a directory contains"
    );
}

#[test]
fn removed_files_and_directories_are_forgotten() {
    let dir = plain_libs::temporary::tempdir().unwrap();
    let file = dir.path().join("gone.mp4");
    assert_eq!(
        effect_for(&file, &EventKind::Remove(RemoveKind::File), false),
        Effect::Forget
    );
    assert_eq!(
        effect_for(
            &dir.path().join("album"),
            &EventKind::Remove(RemoveKind::Folder),
            false
        ),
        Effect::Forget,
        "a deleted directory cannot be scanned"
    );
}

#[test]
fn an_excluded_path_is_forgotten_rather_than_indexed() {
    let dir = plain_libs::temporary::tempdir().unwrap();
    let path = dir.path().join("cached.mp4");
    std::fs::write(&path, b"x").unwrap();
    for kind in [
        EventKind::Create(plain_libs::file_events::event::CreateKind::File),
        EventKind::Modify(plain_libs::file_events::event::ModifyKind::Any),
    ] {
        assert_eq!(
            effect_for(&path, &kind, true),
            Effect::Forget,
            "a file the policy excludes must leave the catalog, not enter it"
        );
    }
}

#[test]
fn a_rename_forgets_the_old_path_and_indexes_the_current_file() {
    let dir = plain_libs::temporary::tempdir().unwrap();
    let old = dir.path().join("old.mp4");
    let new = dir.path().join("new.mp4");
    std::fs::write(&old, b"x").unwrap();
    std::fs::rename(&old, &new).unwrap();
    for mode in [
        RenameMode::From,
        RenameMode::To,
        RenameMode::Both,
        RenameMode::Any,
    ] {
        let kind = EventKind::Modify(ModifyKind::Name(mode));
        assert_eq!(effect_for(&old, &kind, false), Effect::Forget);
        assert_eq!(effect_for(&new, &kind, false), Effect::Index);
        assert_eq!(effect_for(&new, &kind, true), Effect::Forget);
    }
}

#[test]
fn a_directory_arriving_by_create_or_rename_is_scanned() {
    let root = plain_libs::temporary::tempdir().unwrap();
    let old = root.path().join("old");
    let new = root.path().join("new");
    std::fs::create_dir(&old).unwrap();
    std::fs::rename(&old, &new).unwrap();
    let kind = EventKind::Modify(ModifyKind::Name(RenameMode::Both));
    assert_eq!(effect_for(&old, &kind, false), Effect::Forget);
    assert_eq!(effect_for(&new, &kind, false), Effect::RescanSubtree);
    assert_eq!(
        effect_for(
            &new,
            &EventKind::Create(plain_libs::file_events::event::CreateKind::Folder),
            false
        ),
        Effect::RescanSubtree
    );
}

#[cfg(target_os = "linux")]
#[test]
fn linux_file_writes_only_reach_indexing_after_the_writer_closes() {
    use plain_libs::file_events::event::{AccessKind, AccessMode, CreateKind, DataChange};
    assert!(completed_event(Event::new(EventKind::Create(CreateKind::File))).is_none());
    assert!(
        completed_event(Event::new(EventKind::Modify(ModifyKind::Data(
            DataChange::Content
        ))))
        .is_none()
    );
    assert!(
        completed_event(Event::new(EventKind::Access(AccessKind::Open(
            AccessMode::Read
        ))))
        .is_none()
    );
    let event = Event::new(EventKind::Access(AccessKind::Close(AccessMode::Write)))
        .add_path("/media/closed.png".into());
    let event = completed_event(event).unwrap();
    assert_eq!(event.kind, EventKind::Modify(ModifyKind::Any));
    assert_eq!(
        event.paths,
        vec![std::path::PathBuf::from("/media/closed.png")]
    );
}

#[test]
fn watch_registration_uses_native_recursion_or_only_allowed_directory_watches() {
    #[derive(Default)]
    struct RecordingWatcher(Vec<(std::path::PathBuf, RecursiveMode)>);
    impl Watcher for RecordingWatcher {
        fn new<F: plain_libs::file_events::EventHandler>(
            _: F,
        ) -> plain_libs::file_events::Result<Self> {
            Ok(Self::default())
        }
        fn watch(
            &mut self,
            path: &Path,
            mode: RecursiveMode,
        ) -> plain_libs::file_events::Result<()> {
            self.0.push((path.to_owned(), mode));
            Ok(())
        }
        fn unwatch(&mut self, _: &Path) -> plain_libs::file_events::Result<()> {
            Ok(())
        }
    }
    let directory = watch_directory_fixture();
    let root = directory.path();
    std::fs::create_dir_all(root.join("project/src")).unwrap();
    std::fs::create_dir_all(root.join("project/cache/objects")).unwrap();
    std::fs::create_dir_all(root.join("repository/.git/objects")).unwrap();
    let scope = crate::features::files::index_scope::Scope {
        volumes: Vec::new(),
        directories: vec![crate::features::files::index_scope::normalized(root)],
        exclusions: Vec::new(),
        defaults: crate::features::files::index_scope::Defaults {
            excluded_directories: Vec::new(),
            excluded_names: vec!["cache".into()],
        },
    };
    let mut watcher = RecordingWatcher::default();
    let mut watched = std::collections::BTreeSet::new();
    let (_, stopped) = tokio::sync::watch::channel(false);
    watch_tree(&mut watcher, &mut watched, root, Some(&scope), &stopped).unwrap();
    if cfg!(any(target_os = "macos", target_os = "windows")) {
        assert_eq!(watcher.0, vec![(root.to_owned(), RecursiveMode::Recursive)]);
        watch_tree(
            &mut watcher,
            &mut watched,
            &root.join("project"),
            Some(&scope),
            &stopped,
        )
        .unwrap();
        assert_eq!(watcher.0.len(), 1);
    } else {
        assert_eq!(watcher.0.len(), 4);
        assert!(watched.contains(&root.join("repository")));
        assert!(
            watcher
                .0
                .iter()
                .all(|(path, mode)| !path.starts_with(root.join("project/cache"))
                    && !path.starts_with(root.join("repository/.git"))
                    && *mode == RecursiveMode::NonRecursive)
        );
    }
}

#[test]
fn watcher_excluded_event_bursts_do_not_fill_the_watch_queue() {
    let directory = watch_directory_fixture();
    let root = directory.path();
    let scope = crate::features::files::index_scope::Scope {
        volumes: Vec::new(),
        directories: vec![crate::features::files::index_scope::normalized(root)],
        exclusions: vec![crate::features::files::index_scope::normalized(
            &root.join("build"),
        )],
        defaults: crate::features::files::index_scope::Defaults {
            excluded_directories: Vec::new(),
            excluded_names: vec!["lost+found".into()],
        },
    };
    let queue = EventQueue::default();
    for path in [
        ".git/objects/item",
        ".internal/cache/item",
        ".plain-trash/nested/deleted.txt",
        "lost+found/item",
    ] {
        let event = Event::new(EventKind::Modify(ModifyKind::Any)).add_path(root.join(path));
        queue.enqueue(Some(&scope), event).unwrap();
    }
    assert!(queue.take().is_empty());
    let ordinary_trash =
        Event::new(EventKind::Modify(ModifyKind::Any)).add_path(root.join("trash/kept.txt"));
    queue.enqueue(Some(&scope), ordinary_trash.clone()).unwrap();
    assert_eq!(queue.take().pop_front().unwrap(), ordinary_trash);
    for index in 0..4096 {
        let event = Event::new(EventKind::Modify(ModifyKind::Any))
            .add_path(root.join(format!("build/{index}")));
        queue.enqueue(Some(&scope), event).unwrap();
    }
    assert!(queue.take().is_empty());
    let event = Event::new(EventKind::Modify(ModifyKind::Name(RenameMode::Both)))
        .add_path(root.join("build/old"))
        .add_path(root.join("new"));
    queue.enqueue(Some(&scope), event.clone()).unwrap();
    assert_eq!(queue.take().pop_front().unwrap(), event);
    queue.enqueue(Some(&scope), Event::new(EventKind::Other)).unwrap();
    assert_eq!(queue.take().pop_front().unwrap().kind, EventKind::Other);
}

#[test]
fn an_inaccessible_watch_root_is_skipped_without_marking_it_watched() {
    let directory = watch_directory_fixture();
    let mut watcher = DeniedWatcher {
        denied: directory.path().to_owned(),
        ..Default::default()
    };
    let mut watched = std::collections::BTreeSet::new();
    let (_, stopped) = tokio::sync::watch::channel(false);
    watch_tree(&mut watcher, &mut watched, directory.path(), None, &stopped).unwrap();
    assert!(watched.is_empty());
    assert_eq!(watcher.calls, vec![directory.path().to_owned()]);
}

#[test]
fn git_project_events_are_skipped_without_disabling_other_file_events() {
    let home = std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).unwrap();
    let directory = plain_libs::temporary::Builder::new()
        .prefix("watch-scope-")
        .tempdir_in(home)
        .unwrap();
    assert!(crate::features::media::catalog_paths::scan_excluded_root(directory.path()).is_none());
    let repo = directory.path().join("project");
    std::fs::create_dir_all(repo.join(".git")).unwrap();
    let queue = EventQueue::default();
    let excluded = Event::new(EventKind::Remove(
        plain_libs::file_events::event::RemoveKind::File,
    ))
    .add_path(repo.join("file.txt"));
    queue.enqueue(None, excluded).unwrap();
    assert!(queue.take().is_empty());
    for path in ["file.txt", "child/image.png", ".git/objects/index", ""] {
        let update = Event::new(EventKind::Modify(ModifyKind::Metadata(
            plain_libs::file_events::event::MetadataKind::Any,
        )))
        .add_path(repo.join(path));
        queue.enqueue(None, update).unwrap();
        assert!(
            queue.take().is_empty(),
            "Git update entered the queue: {path}"
        );
    }
    let included = Event::new(EventKind::Remove(
        plain_libs::file_events::event::RemoveKind::File,
    ))
    .add_path(directory.path().join("report.txt"));
    queue.enqueue(None, included.clone()).unwrap();
    assert_eq!(queue.take().pop_front().unwrap().paths, included.paths);
}

struct GatedWatcher {
    entered: Option<tokio::sync::oneshot::Sender<()>>,
    release: std::sync::mpsc::Receiver<()>,
    dropped: Option<tokio::sync::oneshot::Sender<()>>,
    calls: std::sync::Arc<std::sync::atomic::AtomicUsize>,
    callback: Box<dyn FnMut(plain_libs::file_events::Result<Event>) + Send>,
}

impl Watcher for GatedWatcher {
    fn new<F: plain_libs::file_events::EventHandler>(
        _: F,
    ) -> plain_libs::file_events::Result<Self> {
        unreachable!()
    }

    fn watch(&mut self, path: &Path, _: RecursiveMode) -> plain_libs::file_events::Result<()> {
        self.calls.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        if let Some(entered) = self.entered.take() {
            entered.send(()).unwrap();
            self.release
                .recv_timeout(std::time::Duration::from_secs(5))
                .map_err(|_| {
                    plain_libs::file_events::Error::io(std::io::ErrorKind::TimedOut.into())
                })?;
            (self.callback)(Ok(
                Event::new(EventKind::Modify(ModifyKind::Any)).add_path(path.join("changed.txt"))
            ));
        }
        Ok(())
    }

    fn unwatch(&mut self, _: &Path) -> plain_libs::file_events::Result<()> {
        Ok(())
    }
}

impl Drop for GatedWatcher {
    fn drop(&mut self) {
        if let Some(dropped) = self.dropped.take() {
            let _ = dropped.send(());
        }
    }
}

#[tokio::test]
async fn starting_a_watcher_returns_before_registration_and_signals_readiness() {
    let directory = watch_directory_fixture();
    std::fs::write(directory.path().join("changed.txt"), b"fixture").unwrap();
    let (entered, ready) = tokio::sync::oneshot::channel();
    let (release, gate) = std::sync::mpsc::channel();
    let (dropped, gone) = tokio::sync::oneshot::channel();
    let calls = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let (send, mut events) = tokio::sync::mpsc::unbounded_channel();
    let mut handle = start_with_watcher(
        &[directory.path().to_owned()],
        None,
        |callback| {
            Ok(GatedWatcher {
                entered: Some(entered),
                release: gate,
                dropped: Some(dropped),
                calls,
                callback,
            })
        },
        move |event| {
            send.send(event).unwrap();
            async { Ok(()) }
        },
    )
    .unwrap();
    ready.await.unwrap();
    assert!(!*handle.ready.borrow());
    assert!(
        events.try_recv().is_err(),
        "registration must still be gated after start returns"
    );
    release.send(()).unwrap();
    handle.ready.wait_for(|ready| *ready).await.unwrap();
    let change = tokio::time::timeout(std::time::Duration::from_secs(5), events.recv())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(change.kind, EventKind::Modify(ModifyKind::Any));
    assert_eq!(change.paths, vec![directory.path().join("changed.txt")]);
    drop(handle);
    tokio::time::timeout(std::time::Duration::from_secs(5), gone)
        .await
        .unwrap()
        .unwrap();
}

#[tokio::test]
async fn replacing_a_watcher_cancels_registration_before_the_next_root() {
    let directory = watch_directory_fixture();
    let roots: Vec<_> = ["first", "second"]
        .map(|name| directory.path().join(name))
        .into();
    for root in &roots {
        std::fs::create_dir(root).unwrap();
    }
    let (entered, ready) = tokio::sync::oneshot::channel();
    let (release, gate) = std::sync::mpsc::channel();
    let (dropped, gone) = tokio::sync::oneshot::channel();
    let calls = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let observed = calls.clone();
    let handled = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let observed_handlers = handled.clone();
    let handle = start_with_watcher(
        &roots,
        None,
        |callback| {
            Ok(GatedWatcher {
                entered: Some(entered),
                release: gate,
                dropped: Some(dropped),
                calls,
                callback,
            })
        },
        move |_| {
            handled.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            async { Ok(()) }
        },
    )
    .unwrap();
    ready.await.unwrap();
    drop(handle);
    release.send(()).unwrap();
    tokio::time::timeout(std::time::Duration::from_secs(5), gone)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(observed.load(std::sync::atomic::Ordering::SeqCst), 1);
    assert_eq!(
        observed_handlers.load(std::sync::atomic::Ordering::SeqCst),
        0
    );
}

#[tokio::test]
async fn dropping_a_watcher_cancels_a_pending_catalog_handler() {
    let directory = watch_directory_fixture();
    let (entered, ready) = tokio::sync::oneshot::channel();
    let (release, gate) = std::sync::mpsc::channel();
    let (dropped, gone) = tokio::sync::oneshot::channel();
    let calls = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let (send, mut processing) = tokio::sync::mpsc::unbounded_channel();
    let handle = start_with_watcher(
        &[directory.path().to_owned()],
        None,
        |callback| {
            Ok(GatedWatcher {
                entered: Some(entered),
                release: gate,
                dropped: Some(dropped),
                calls,
                callback,
            })
        },
        move |_| {
            send.send(()).unwrap();
            std::future::pending()
        },
    )
    .unwrap();
    ready.await.unwrap();
    release.send(()).unwrap();
    processing.recv().await.unwrap();
    drop(handle);
    tokio::time::timeout(std::time::Duration::from_secs(5), gone)
        .await
        .unwrap()
        .unwrap();
}

#[tokio::test]
async fn directory_scanning_waits_for_watch_registration_and_remains_cancellable() {
    use crate::features::services::files::{catalog_scan::NativeMediaCatalog, media_scans::Status};
    use std::future::Future;
    for cancel in [false, true] {
        let directory = watch_directory_fixture();
        let source = directory.path().join("source");
        std::fs::create_dir(&source).unwrap();
        let document = source.join("document.txt");
        std::fs::write(&document, b"fixture").unwrap();
        let core = crate::test_runtime::Core::open(&directory.path().join("core")).unwrap();
        let state = core.runtime_state();
        let catalog = NativeMediaCatalog::new(state.clone());
        let (started, ready) = tokio::sync::watch::channel(false);
        let (stop, _stopped) = tokio::sync::watch::channel(false);
        state.media_watch.lock().unwrap().insert(
            "fixture-volume".into(),
            WatcherHandle {
                task: tokio::spawn(std::future::pending()),
                stop,
                ready,
            },
        );
        let mut scan = Box::pin(catalog.scan_directory(source.to_str().unwrap()));
        let mut context = std::task::Context::from_waker(std::task::Waker::noop());
        assert!(scan.as_mut().poll(&mut context).is_pending());
        assert_eq!(
            started.receiver_count(),
            2,
            "the scan must wait on watcher readiness"
        );
        assert!(
            catalog
                .by_path(
                    crate::features::enums::DataType::Doc,
                    document.to_str().unwrap()
                )
                .unwrap()
                .is_none()
        );
        if cancel {
            state.media_scans.cancel(None).unwrap();
        } else {
            started.send_replace(true);
        }
        let result = tokio::time::timeout(std::time::Duration::from_secs(5), scan)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(
            result.status,
            if cancel {
                Status::Canceled
            } else {
                Status::Completed
            }
        );
        assert_eq!(
            catalog
                .by_path(
                    crate::features::enums::DataType::Doc,
                    document.to_str().unwrap()
                )
                .unwrap()
                .is_some(),
            !cancel
        );
        core.stop_core().await;
    }
}

pub(crate) fn pending_watcher(
    root: &Path,
) -> (
    WatcherHandle,
    tokio::sync::oneshot::Receiver<()>,
    std::sync::mpsc::Sender<()>,
) {
    let (entered, ready) = tokio::sync::oneshot::channel();
    let (release, gate) = std::sync::mpsc::channel();
    let handle = start_with_watcher(
        &[root.to_owned()],
        None,
        |callback| {
            Ok(GatedWatcher {
                entered: Some(entered),
                release: gate,
                dropped: None,
                calls: Default::default(),
                callback,
            })
        },
        |_| async { Ok(()) },
    )
    .unwrap();
    (handle, ready, release)
}

#[test]
fn marker_changes_reach_the_queue_only_inside_the_index_scope() {
    let fixture = watch_directory_fixture();
    let root = fixture.path();
    let scope = crate::features::files::index_scope::Scope {
        volumes: Vec::new(),
        directories: vec![crate::features::files::index_scope::normalized(root)],
        exclusions: vec![crate::features::files::index_scope::normalized(
            &root.join("private"),
        )],
        defaults: Default::default(),
    };
    let queue = EventQueue::default();
    for name in [".nomedia", ".git"] {
        for parent in [root.join("private"), root.join("public")] {
            let event = Event::new(EventKind::Remove(RemoveKind::Any)).add_path(parent.join(name));
            queue.enqueue(Some(&scope), event).unwrap();
        }
        assert_eq!(
            queue.take().pop_front().unwrap().paths,
            [root.join("public").join(name)]
        );
        assert!(queue.take().is_empty());
    }
}

#[test]
fn configured_repository_root_can_report_marker_removal() {
    let directory = watch_directory_fixture();
    let root = directory.path();
    std::fs::create_dir_all(root.join(".git/objects")).unwrap();
    std::fs::create_dir(root.join("src")).unwrap();
    let mut watcher = DeniedWatcher::default();
    let mut watched = std::collections::BTreeSet::new();
    let (_, stopped) = tokio::sync::watch::channel(false);
    watch_tree(&mut watcher, &mut watched, root, None, &stopped).unwrap();
    assert_eq!(watcher.calls, [root.to_owned()]);
    let queue = EventQueue::default();
    let changed = Event::new(EventKind::Modify(ModifyKind::Any)).add_path(root.join("src/a.rs"));
    queue.enqueue(None, changed).unwrap();
    assert!(queue.take().is_empty());
    std::fs::remove_dir_all(root.join(".git")).unwrap();
    let removed = Event::new(EventKind::Remove(RemoveKind::Folder)).add_path(root.join(".git"));
    queue.enqueue(None, removed.clone()).unwrap();
    assert_eq!(queue.take().pop_front().unwrap(), removed);
}

#[tokio::test]
async fn scope_change_waits_for_previous_watcher_reconciliation_to_exit() {
    use crate::features::services::files::{catalog_scan::NativeMediaCatalog, media_scans::Purpose};
    let directory = watch_directory_fixture();
    let core = crate::test_runtime::Core::open(&directory.path().join("core")).unwrap();
    let state = core.runtime_state();
    let catalog = NativeMediaCatalog::new(state.clone());
    let volume = state.db.register_volume(directory.path()).unwrap().unwrap();
    let session = state.media_scans.begin_discovery(Purpose::Reconcile).unwrap();
    let (stop, mut stopped) = tokio::sync::watch::channel(false);
    let (_, ready) = tokio::sync::watch::channel(true);
    let (release, finish) = tokio::sync::oneshot::channel();
    let task = tokio::spawn(async move {
        stopped.changed().await.unwrap();
        finish.await.unwrap();
        drop(session);
    });
    state.media_watch.lock().unwrap().insert(volume.clone(), WatcherHandle { task, stop, ready });
    let change = catalog.refresh_scope(&volume);
    tokio::pin!(change);
    let first = futures_util::poll!(change.as_mut());
    assert!(first.is_pending(), "scope changed before watcher exit: {first:?}");
    release.send(()).unwrap();
    change.await.unwrap();
    assert!(!state.media_watch.lock().unwrap().contains_key(&volume));
    core.stop_core().await;
}

#[tokio::test]
async fn overflow_reconciliation_preserves_accepted_changes_and_rename_order() {
    let directory = watch_directory_fixture();
    let root = directory.path();
    let change = |name| Event::new(EventKind::Modify(ModifyKind::Any)).add_path(root.join(name));
    let (send, mut events) = tokio::sync::mpsc::unbounded_channel();
    let resume = std::sync::Arc::new(tokio::sync::Notify::new());
    let gate = resume.clone();
    let mut callback = None;
    let handle = start_with_watcher(
        &[root.to_owned()],
        None,
        |mut notify| {
            for i in 0..257 {
                notify(Ok(Event::new(EventKind::Remove(RemoveKind::File))
                    .add_path(root.join(format!("before-{i}")))));
            }
            notify(Ok(Event {
                rescan_reason: Some("FSEvents UserDropped"),
                ..Event::new(EventKind::Other)
            }));
            callback = Some(notify);
            Ok(DeniedWatcher::default())
        },
        move |event| {
            let recovering = event.kind == EventKind::Other;
            let gate = gate.clone();
            send.send(event).unwrap();
            async move {
                if recovering {
                    gate.notified().await;
                }
                Ok(())
            }
        },
    )
    .unwrap();
    let mut recovery = None;
    let mut removed = 0;
    for _ in 0..258 {
        let event = events.recv().await.unwrap();
        if event.kind == EventKind::Other {
            assert!(recovery.replace(event).is_none());
        } else {
            assert_eq!(event.kind, EventKind::Remove(RemoveKind::File));
            assert_eq!(event.paths, [root.join(format!("before-{removed}"))]);
            removed += 1;
        }
    }
    let recovery = recovery.unwrap();
    assert_eq!(recovery.kind, EventKind::Other);
    assert_eq!(recovery.paths, [root]);
    let mut notify = callback.unwrap();
    let subtree = Event::new(EventKind::Other).add_path(root.join("subtree"));
    notify(Ok(recovery.clone()));
    notify(Ok(recovery.clone()));
    notify(Ok(subtree.clone()));
    let rename = Event::new(EventKind::Modify(ModifyKind::Name(RenameMode::Both)))
        .add_path(root.join("old"))
        .add_path(root.to_owned());
    notify(Ok(rename.clone()));
    notify(Ok(subtree.clone()));
    notify(Ok(change("during.txt")));
    let next = tokio::time::timeout(std::time::Duration::from_secs(5), events.recv());
    assert_eq!(next.await.unwrap().unwrap(), change("during.txt"));
    notify(Ok(
        Event::new(EventKind::Remove(RemoveKind::File)).add_path(root.join("gone.png"))
    ));
    assert_eq!(events.recv().await.unwrap().paths, [root.join("gone.png")]);
    resume.notify_one();
    let merged = recovery.clone().add_path(root.join("subtree"));
    assert_eq!(events.recv().await.unwrap(), merged);
    notify(Ok(recovery.clone()));
    notify(Ok(change("next.txt")));
    assert_eq!(events.recv().await.unwrap(), change("next.txt"));
    resume.notify_one();
    assert_eq!(events.recv().await.unwrap(), rename);
    assert_eq!(events.recv().await.unwrap(), merged);
    notify(Ok(recovery.clone()));
    resume.notify_one();
    assert_eq!(events.recv().await.unwrap(), recovery);
    resume.notify_one();
    notify(Ok(change("after.txt")));
    assert_eq!(events.recv().await.unwrap(), change("after.txt"));
    handle.stop().await.unwrap();
}

#[cfg(target_os = "macos")]
#[test]
fn excluded_changes_do_not_reach_the_native_index_callback() {
    let dir = watch_directory_fixture();
    let root = dir.path().canonicalize().unwrap();
    let excluded = root.join("ignored");
    let visible = root.join("ignored-neighbor");
    std::fs::create_dir(&excluded).unwrap();
    std::fs::create_dir(&visible).unwrap();
    let scope = Scope {
        directories: vec![root.to_str().unwrap().to_owned()],
        exclusions: vec![excluded.to_str().unwrap().to_owned()],
        defaults: Default::default(),
        volumes: Vec::new(),
    };
    let (tx, rx) = std::sync::mpsc::channel();
    let excluded_paths = native_exclusions(std::slice::from_ref(&root), Some(&scope));
    let mut watcher =
        plain_libs::file_events::RecommendedWatcher::with_exclusions(tx, &excluded_paths).unwrap();
    watcher.watch(&root, RecursiveMode::Recursive).unwrap();
    let ignored = excluded.join("temporary.txt");
    let kept = visible.join("image.png");
    assert!(!scope.contains(&ignored));
    assert!(scope.contains(&kept));
    std::fs::write(&ignored, b"temporary").unwrap();
    std::fs::write(&kept, b"image").unwrap();
    let mut removed = false;
    loop {
        let event = rx
            .recv_timeout(std::time::Duration::from_secs(5))
            .unwrap()
            .unwrap();
        assert!(
            !event.paths.contains(&ignored),
            "excluded event reached the callback"
        );
        if event.paths.contains(&kept) {
            if removed {
                assert!(matches!(event.kind, EventKind::Remove(_)));
                break;
            }
            std::fs::remove_file(&kept).unwrap();
            removed = true;
        }
    }
}

#[cfg(target_os = "macos")]
#[test]
fn native_exclusions_preserve_data_volume_and_cloud_events() {
    let scope = Scope {
        directories: vec!["/".into()],
        exclusions: Vec::new(),
        defaults: Default::default(),
        volumes: Vec::new(),
    };
    let excluded = native_exclusions(&["/".into()], Some(&scope));
    assert!(excluded.iter().any(|dir| dir == Path::new("/private")));
    for path in [
        "/System/Volumes/Data/Users/fixture/Downloads",
        "/Users/fixture/Downloads",
        "/Users/fixture/Library/Mobile Documents/com~apple~CloudDocs",
    ] {
        assert!(!excluded.iter().any(|dir| Path::new(path).starts_with(dir)));
    }
    assert!(native_exclusions(&["/Users/fixture/Downloads".into()], Some(&scope)).is_empty());
    assert!(native_exclusions(&["/".into()], None).is_empty());
}

#[tokio::test]
async fn queued_reconciliations_walk_each_affected_tree_once() {
    use crate::features::services::files::{catalog_scan::NativeMediaCatalog, indexing};
    use plain_libs::file_events::event::CreateKind;
    use std::sync::{Arc, atomic::Ordering};

    let fixture = watch_directory_fixture();
    let root = fixture.path().join("media");
    let first = root.join("first");
    let nested = first.join("nested");
    let second = root.join("second");
    let unrelated = root.join("unrelated");
    for dir in [&nested, &second, &unrelated] {
        std::fs::create_dir_all(dir).unwrap();
        std::fs::write(dir.join("item.txt"), b"fixture").unwrap();
    }
    let core = crate::test_runtime::Core::open(&fixture.path().join("core")).unwrap();
    let state = core.runtime_state();
    indexing::set_directories(&state.db, &[root.to_string_lossy().into_owned()]).unwrap();
    let catalog = NativeMediaCatalog::new(state);
    catalog.configure_scan_directories(None).unwrap();
    let worker = catalog.clone();
    let (send, mut handled) = tokio::sync::mpsc::unbounded_channel();
    let gate = Arc::new(tokio::sync::Notify::new());
    let resume = gate.clone();
    let mut callback = None;
    let handle = start_with_watcher(
        &[root.clone()],
        None,
        |notify| {
            callback = Some(notify);
            Ok(DeniedWatcher::default())
        },
        move |event| {
            let catalog = worker.clone();
            let gate = gate.clone();
            let send = send.clone();
            async move {
                match event.kind {
                    EventKind::Other if event.paths.is_empty() => {
                        send.send("blocked").unwrap();
                        gate.notified().await;
                    }
                    EventKind::Other => catalog.apply_watch_event(event).await.unwrap(),
                    EventKind::Modify(ModifyKind::Name(RenameMode::Both)) => {
                        send.send("drained").unwrap()
                    }
                    EventKind::Create(_) => send.send("unmerged").unwrap(),
                    _ => send.send("queued").unwrap(),
                }
                Ok(())
            }
        },
    )
    .unwrap();
    let mut notify = callback.unwrap();
    notify(Ok(Event::new(EventKind::Other)));
    assert_eq!(handled.recv().await, Some("blocked"));
    for _ in 0..512 {
        notify(Ok(
            Event::new(EventKind::Create(CreateKind::Folder)).add_path(first.clone())
        ));
        for dir in [&first, &second, &nested] {
            notify(Ok(Event::new(EventKind::Other).add_path(dir.clone())));
        }
    }
    notify(Ok(Event::new(EventKind::Modify(ModifyKind::Name(
        RenameMode::Both,
    )))
    .add_path(root.join("previous"))
    .add_path(root.clone())));
    notify(Ok(
        Event::new(EventKind::Modify(ModifyKind::Any)).add_path(root.join("barrier.txt"))
    ));
    assert_eq!(handled.recv().await, Some("queued"));
    resume.notify_one();
    assert_eq!(handled.recv().await, Some("drained"));
    handle.stop().await.unwrap();
    assert_eq!(catalog.directory_walks.load(Ordering::Relaxed), 2);
    for dir in [&nested, &second, &unrelated] {
        let path = dir.join("item.txt");
        let row = catalog
            .by_path(
                crate::features::enums::DataType::Doc,
                path.to_str().unwrap(),
            )
            .unwrap();
        assert_eq!(row.is_some(), dir != &unrelated);
    }
    core.stop_core().await;
}

#[tokio::test]
async fn storm_queued_subtrees_stay_local() {
    exercise_scan_storm(Storm::Repeated).await;
}

#[tokio::test]
async fn storm_overflow_and_loss_preserve_file_updates() {
    exercise_scan_storm(Storm::Overflow).await;
}

#[tokio::test]
async fn storm_distinct_paths_overflow_once() {
    exercise_scan_storm(Storm::Distinct).await;
}

#[tokio::test]
async fn storm_loss_after_recovery_starts_needs_another_walk() {
    exercise_scan_storm(Storm::LateLoss).await;
}

enum Storm {
    Repeated,
    Distinct,
    Overflow,
    LateLoss,
}

async fn exercise_scan_storm(storm: Storm) {
    use crate::features::{
        enums::DataType,
        services::files::{catalog_scan::NativeMediaCatalog, indexing},
    };
    use std::{
        sync::{Arc, atomic::Ordering},
        time::Duration,
    };
    use tokio::sync::{Notify, Semaphore, mpsc};

    async fn next<T>(receiver: &mut mpsc::UnboundedReceiver<T>) -> T {
        tokio::time::timeout(Duration::from_secs(5), receiver.recv())
            .await
            .expect("watcher stopped making progress")
            .unwrap()
    }

    let fixture = watch_directory_fixture();
    let root = fixture.path().join("media");
    let subtree = root.join("album");
    let old = subtree.join("old.png");
    let new = subtree.join("new.png");
    let missed = root.join("missed.png");
    std::fs::create_dir_all(&subtree).unwrap();
    std::fs::write(&old, b"old").unwrap();
    let core = crate::test_runtime::Core::open(&fixture.path().join("core")).unwrap();
    let state = core.runtime_state();
    indexing::set_directories(&state.db, &[root.to_string_lossy().into_owned()]).unwrap();
    let mut catalog = NativeMediaCatalog::new(state);
    catalog.configure_scan_directories(None).unwrap();
    let gate = Arc::new((Notify::new(), Semaphore::new(0)));
    catalog.read_gate = Some(gate.clone());
    let worker = catalog.clone();
    let (send, mut handled) = mpsc::unbounded_channel();
    let (walks, mut scanned) = mpsc::unbounded_channel();
    let resume = Arc::new(Notify::new());
    let pause = resume.clone();
    let mut callback = None;
    let handle = start_with_watcher(
        &[root.clone()],
        None,
        |notify| {
            callback = Some(notify);
            Ok(DeniedWatcher::default())
        },
        move |event| {
            let catalog = worker.clone();
            let send = send.clone();
            let walks = walks.clone();
            let pause = pause.clone();
            async move {
                match event.kind {
                    EventKind::Other => {
                        let paths = event.paths.clone();
                        catalog.apply_watch_event(event).await.unwrap();
                        walks.send(paths).unwrap();
                    }
                    EventKind::Modify(ModifyKind::Name(RenameMode::Both)) => {
                        walks.send(Vec::new()).unwrap();
                    }
                    _ if event.paths[0].ends_with("pause") => {
                        send.send(()).unwrap();
                        pause.notified().await;
                    }
                    _ if event.paths[0].ends_with("checkpoint") => send.send(()).unwrap(),
                    _ => catalog.apply_watch_event(event).await.unwrap(),
                }
                Ok(())
            }
        },
    )
    .unwrap();
    let mut notify = callback.unwrap();
    let change = |path| {
        Event::new(EventKind::Modify(ModifyKind::Name(RenameMode::Any))).add_path(path)
    };
    let indexed = |path: &Path| {
        catalog
            .by_path(DataType::Image, path.to_str().unwrap())
            .unwrap()
            .is_some()
    };
    let request = Event::new(EventKind::Other).add_path(subtree.clone());
    let dropped = Event {
        rescan_reason: Some("FSEvents UserDropped"),
        ..Event::new(EventKind::Other)
    };
    notify(Ok(Event::new(EventKind::Other).add_path(root.clone())));
    let wait = Duration::from_secs(5);
    tokio::time::timeout(wait, gate.0.notified()).await.unwrap();
    assert!(indexed(&old));
    for batch in 0..8 {
        for i in 0..128 {
            let event = match storm {
                Storm::Distinct => {
                    Event::new(EventKind::Other).add_path(subtree.join(format!("dir-{batch}-{i}")))
                }
                _ => request.clone(),
            };
            notify(Ok(event));
        }
        notify(Ok(change(root.join("checkpoint"))));
        next(&mut handled).await;
    }
    notify(Ok(change(root.join("pause"))));
    next(&mut handled).await;
    std::fs::write(&new, b"new").unwrap();
    std::fs::remove_file(&old).unwrap();
    notify(Ok(change(new.clone())));
    notify(Ok(
        Event::new(EventKind::Remove(RemoveKind::File)).add_path(old.clone())
    ));
    let overflow = matches!(storm, Storm::Overflow | Storm::LateLoss);
    if overflow {
        for _ in 0..QUEUE_CAPACITY - 3 {
            notify(Ok(request.clone()));
        }
    }
    notify(Ok(change(root.join("checkpoint"))));
    if overflow {
        for _ in QUEUE_CAPACITY - 3..1024 {
            notify(Ok(request.clone()));
        }
        std::fs::write(&missed, b"missed").unwrap();
        notify(Ok(dropped.clone()));
    }
    resume.notify_one();
    next(&mut handled).await;
    if overflow {
        for _ in 0..8 {
            for _ in 0..128 {
                notify(Ok(dropped.clone()));
            }
            notify(Ok(change(root.join("checkpoint"))));
            next(&mut handled).await;
        }
    }
    assert!(indexed(&new) && !indexed(&old) && !indexed(&missed));
    assert_eq!(catalog.directory_walks.load(Ordering::Relaxed), 1);
    gate.1.add_permits(1);
    assert_eq!(next(&mut scanned).await, [root.clone()]);
    let late = root.join("late.png");
    let late_loss = matches!(storm, Storm::LateLoss);
    if late_loss {
        tokio::time::timeout(wait, gate.0.notified()).await.unwrap();
        assert_eq!(catalog.directory_walks.load(Ordering::Relaxed), 2);
        std::fs::write(&late, b"late").unwrap();
        for _ in 0..1024 {
            notify(Ok(dropped.clone()));
        }
        notify(Ok(change(root.join("checkpoint"))));
        next(&mut handled).await;
    }
    gate.1.add_permits(16);
    let target = if matches!(storm, Storm::Repeated) {
        &subtree
    } else {
        &root
    };
    for _ in 0..=usize::from(late_loss) {
        assert_eq!(next(&mut scanned).await, [target.clone()]);
    }
    notify(Ok(
        Event::new(EventKind::Modify(ModifyKind::Name(RenameMode::Both)))
            .add_path(root.join("previous")).add_path(root.clone())
    ));
    assert!(next(&mut scanned).await.is_empty());
    handle.stop().await.unwrap();
    assert_eq!(
        catalog.directory_walks.load(Ordering::Relaxed),
        2 + usize::from(late_loss)
    );
    assert!(indexed(&new) && !indexed(&old));
    assert_eq!(indexed(&missed), overflow);
    assert_eq!(indexed(&late), late_loss);
    core.stop_core().await;
}

thread_local! {
    pub(super) static TARGET_CHECKS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

#[test]
fn pending_writes_check_exclusions_once_per_path_and_check_again_after_dispatch() {
    let fixture = watch_directory_fixture();
    let path = fixture.path().join("item.txt");
    std::fs::write(&path, b"fixture").unwrap();
    let event = Event::new(EventKind::Modify(ModifyKind::Any)).add_path(path);
    let queue = EventQueue::default();
    TARGET_CHECKS.set(0);
    for _ in 0..1024 {
        queue.enqueue(None, event.clone()).unwrap();
    }
    assert_eq!(TARGET_CHECKS.get(), 1);
    assert_eq!(queue.take().pop_front(), Some(event.clone()));
    std::fs::create_dir(fixture.path().join(".git")).unwrap();
    queue.enqueue(None, event).unwrap();
    assert_eq!(TARGET_CHECKS.get(), 2);
    assert!(queue.take().is_empty());
}

#[tokio::test]
async fn ingress_merges_repeated_writes_before_dispatch() {
    check_ingress(1).await;
}

#[tokio::test]
async fn ingress_delivers_ordered_changes_ahead_of_distinct_writes() {
    check_ingress(4096).await;
}

async fn check_ingress(count: usize) {
    use plain_libs::file_events::event::{CreateKind, MetadataKind};
    let fixture = watch_directory_fixture();
    let root = fixture.path();
    let original = root.join("original.png");
    let renamed = root.join("renamed.png");
    let create = Event::new(EventKind::Create(CreateKind::Any)).add_path(original.clone());
    let rename = Event::new(EventKind::Modify(ModifyKind::Name(RenameMode::Both)))
        .add_path(original.clone())
        .add_path(renamed.clone());
    let remove = Event::new(EventKind::Remove(RemoveKind::File)).add_path(renamed);
    let changes = [create.clone(), rename, remove, create]
        .into_iter()
        .cycle()
        .take(1024)
        .collect::<Vec<_>>();
    let paths: Vec<_> = (0..count)
        .map(|i| root.join(format!("{i:04}.txt")))
        .collect();
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
    let mut callback = None;
    let watcher = start_with_watcher(
        &[root.to_owned()],
        None,
        |mut notify| {
            for i in 0..12288 {
                notify(Ok(Event::new(EventKind::Modify(ModifyKind::Metadata(
                    MetadataKind::Any,
                )))
                .add_path(paths[i % count].clone())));
            }
            for event in &changes {
                notify(Ok(event.clone()));
            }
            callback = Some(notify);
            Ok(DeniedWatcher::default())
        },
        move |event| {
            tx.send(event).unwrap();
            async { Ok(()) }
        },
    )
    .unwrap();
    let mut delivered = Vec::new();
    for expected in changes {
        let actual = tokio::time::timeout(std::time::Duration::from_secs(5), rx.recv())
            .await
            .unwrap()
            .unwrap();
        assert_eq!(actual, expected);
    }
    let mut batches = 0;
    while delivered.len() < count {
        let event = tokio::time::timeout(std::time::Duration::from_secs(5), rx.recv())
            .await
            .unwrap()
            .unwrap();
        assert!(matches!(event.kind, EventKind::Modify(_)));
        assert!(event.paths.len() <= SCAN_BATCH_SIZE);
        batches += 1;
        delivered.extend(event.paths);
    }
    delivered.sort();
    assert_eq!(delivered, paths);
    assert_eq!(batches, count.div_ceil(SCAN_BATCH_SIZE));
    let later = Event::new(EventKind::Modify(ModifyKind::Any)).add_path(paths[0].clone());
    let mut notify = callback.unwrap();
    notify(Ok(later.clone()));
    assert_eq!(rx.recv().await.unwrap(), later);
    watcher.stop().await.unwrap();
}

#[tokio::test]
async fn saturated_writes_leave_ordered_events_available() {
    use plain_libs::file_events::event::MetadataKind;
    let fixture = watch_directory_fixture();
    let root = fixture.path();
    let update = |i| {
        Event::new(EventKind::Modify(ModifyKind::Metadata(MetadataKind::Any)))
            .add_path(root.join(format!("{i}.txt")))
    };
    let remove = Event::new(EventKind::Remove(RemoveKind::File)).add_path(root.join("deleted.png"));
    let (send, mut events) = tokio::sync::mpsc::unbounded_channel();
    let watcher = start_with_watcher(
        &[root.to_owned()],
        None,
        |mut notify| {
            for i in 0..=QUEUE_CAPACITY * SCAN_BATCH_SIZE {
                notify(Ok(update(i)));
            }
            notify(Ok(remove.clone()));
            Ok(DeniedWatcher::default())
        },
        move |event| {
            send.send(event).unwrap();
            async { Ok(()) }
        },
    )
    .unwrap();
    assert_eq!(events.recv().await.unwrap(), remove);
    for _ in 0..QUEUE_CAPACITY {
        let batch = events.recv().await.unwrap();
        assert_eq!(batch.kind, EventKind::Modify(ModifyKind::Any));
        assert_eq!(batch.paths.len(), SCAN_BATCH_SIZE);
    }
    let recovery = tokio::time::timeout(std::time::Duration::from_secs(5), events.recv())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        recovery,
        Event::new(EventKind::Other).add_path(root.to_owned())
    );
    watcher.stop().await.unwrap();
    assert!(events.try_recv().is_err());
}
