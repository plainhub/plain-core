use std::{
    fs,
    time::{Duration, Instant},
};

use crate::temporary::tempdir;

use super::*;
use event::{CreateKind, MetadataKind, ModifyKind};

fn is_root_setup(event: &Event, root: &Path) -> bool {
    matches!(event.paths.as_slice(), [path] if path == root)
        && matches!(
            event.kind,
            EventKind::Create(CreateKind::Folder)
                | EventKind::Modify(ModifyKind::Metadata(MetadataKind::Extended))
        )
        && !event.need_rescan()
}

#[test]
fn setup_filter_only_skips_the_watched_directory_notifications() {
    let root = Path::new("root");
    for kind in [
        EventKind::Create(CreateKind::Folder),
        EventKind::Modify(ModifyKind::Metadata(MetadataKind::Extended)),
    ] {
        let event = Event::new(kind).add_path(root.into());
        assert!(is_root_setup(&event, root));
        assert!(!is_root_setup(&event.add_path(root.join("child")), root));
        assert!(!is_root_setup(
            &Event::new(kind).add_path(root.join("child")),
            root
        ));
    }
    assert!(!is_root_setup(
        &Event::new(EventKind::Other).add_path(root.into()),
        root
    ));
}

#[test]
fn integration() -> std::result::Result<(), Box<dyn std::error::Error>> {
    let dir = tempdir()?;
    let root = dir.path().canonicalize()?;

    let (tx, rx) = std::sync::mpsc::channel();

    let mut watcher = RecommendedWatcher::new(tx)?;

    watcher.watch(&root, RecursiveMode::Recursive)?;

    let file_path = root.join("file.txt");
    fs::write(&file_path, b"Lorem ipsum")?;

    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        let remaining = deadline
            .checked_duration_since(Instant::now())
            .expect("no file event received");
        let event = rx.recv_timeout(remaining)??;
        if !is_root_setup(&event, &root) {
            assert!(!event.need_rescan());
            assert_eq!(event.paths, vec![file_path]);
            break;
        }
    }

    Ok(())
}

#[test]
fn native_watcher_can_move_into_the_service_task() {
    fn require_send<T: Send>() {}
    require_send::<RecommendedWatcher>();
}
