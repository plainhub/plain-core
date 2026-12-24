use super::*;

#[test]
fn watcher_drop_drains_and_releases_the_native_context() {
    let handler: Arc<Mutex<dyn EventHandler>> = Arc::new(Mutex::new(|_| {}));
    let weak = Arc::downgrade(&handler);
    let directory = crate::temporary::tempdir().unwrap();
    let mut watcher = FsEventWatcher::from_event_handler(handler).unwrap();
    watcher
        .watch(directory.path(), RecursiveMode::Recursive)
        .unwrap();
    let context = Arc::downgrade(&watcher.stream.as_ref().unwrap().context);
    drop(watcher);
    assert!(context.upgrade().is_none());
    assert!(weak.upgrade().is_none());
}

#[test]
fn test_steam_context_info_send_and_sync() {
    fn check_send<T: Send + Sync>() {}
    check_send::<StreamContextInfo>();
}

#[test]
fn native_context_callbacks_balance_arc_ownership() {
    use std::sync::atomic::{AtomicUsize, Ordering};
    struct Handler(Arc<AtomicUsize>);
    impl EventHandler for Handler {
        fn handle_event(&mut self, _: Result<Event>) {}
    }
    impl Drop for Handler {
        fn drop(&mut self) {
            self.0.fetch_add(1, Ordering::SeqCst);
        }
    }
    let drops = Arc::new(AtomicUsize::new(0));
    let context = Arc::new(StreamContextInfo {
        active: AtomicBool::new(true),
        event_handler: Arc::new(Mutex::new(Handler(drops.clone()))),
        recursive_info: HashMap::new(),
    });
    let callback_context = Arc::new(Arc::downgrade(&context));
    let weak = Arc::downgrade(&callback_context);
    let pointer = Arc::as_ptr(&callback_context).cast();
    assert_eq!(retain_context(pointer), pointer);
    assert_eq!(Arc::strong_count(&callback_context), 2);
    drop(callback_context);
    drop(context);
    assert_eq!(drops.load(Ordering::SeqCst), 1);
    assert!(weak.upgrade().unwrap().upgrade().is_none());
    release_context(pointer);
    assert!(weak.upgrade().is_none());
}

#[test]
fn deleted_watch_paths_keep_their_canonical_existing_ancestor() {
    let directory = crate::temporary::tempdir().unwrap();
    let alias = directory.path().join("alias");
    let actual = directory.path().join("actual");
    std::fs::create_dir(&actual).unwrap();
    std::os::unix::fs::symlink(&actual, &alias).unwrap();
    let child = alias.join("missing").join("nested");
    assert_eq!(
        canonical_watch_path(&child).unwrap(),
        actual.canonicalize().unwrap().join("missing/nested")
    );
}

#[test]
fn dropping_a_watcher_on_its_event_queue_defers_release_without_self_waiting() {
    struct Handler(std::sync::mpsc::Sender<()>);
    impl EventHandler for Handler {
        fn handle_event(&mut self, _: Result<Event>) {}
    }
    impl Drop for Handler {
        fn drop(&mut self) {
            let _ = self.0.send(());
        }
    }
    extern "C" fn drop_watcher(context: *mut libc::c_void) {
        drop(unsafe { Box::from_raw(context.cast::<FsEventWatcher>()) });
    }
    let (tx, rx) = std::sync::mpsc::channel();
    let directory = crate::temporary::tempdir().unwrap();
    let mut watcher = FsEventWatcher::new(Handler(tx)).unwrap();
    watcher
        .watch(directory.path(), RecursiveMode::Recursive)
        .unwrap();
    let queue = watcher.stream.as_ref().unwrap().queue.as_ptr();
    unsafe {
        dispatch_async_f(queue, Box::into_raw(Box::new(watcher)).cast(), drop_watcher);
    }
    rx.recv_timeout(std::time::Duration::from_secs(5)).unwrap();
}

#[test]
fn callback_keeps_context_alive_and_stops_emitting_when_deactivated() {
    use std::sync::atomic::AtomicUsize;
    let calls = Arc::new(AtomicUsize::new(0));
    let context = Arc::<StreamContextInfo>::new_cyclic(|weak| {
        let weak = weak.clone();
        let calls = calls.clone();
        StreamContextInfo {
            active: AtomicBool::new(true),
            recursive_info: HashMap::from([(PathBuf::from("/watch"), true)]),
            event_handler: Arc::new(Mutex::new(move |_| {
                calls.fetch_add(1, Ordering::SeqCst);
                weak.upgrade()
                    .unwrap()
                    .active
                    .store(false, Ordering::Release);
            })),
        }
    });
    let paths = [c"/watch/file".as_ptr(); 2];
    let flags = [(StreamFlags::ITEM_CREATED | StreamFlags::ITEM_MODIFIED).bits(); 2];
    let callback_context = Arc::downgrade(&context);
    callback(
        ptr::null_mut(),
        ptr::from_ref(&callback_context).cast_mut().cast(),
        2,
        paths.as_ptr().cast_mut().cast(),
        flags.as_ptr(),
        ptr::null(),
    );
    assert_eq!(calls.load(Ordering::SeqCst), 1);
    assert_eq!(Arc::strong_count(&context), 1);
}

#[test]
fn empty_native_batch_does_not_read_null_event_arrays() {
    let context = Arc::new(StreamContextInfo {
        active: AtomicBool::new(true),
        recursive_info: HashMap::new(),
        event_handler: Arc::new(Mutex::new(|_| {})),
    });
    let callback_context = Arc::downgrade(&context);
    callback(
        ptr::null_mut(),
        ptr::from_ref(&callback_context).cast_mut().cast(),
        0,
        ptr::null_mut(),
        ptr::null(),
        ptr::null(),
    );
    assert_eq!(Arc::strong_count(&context), 1);
}

#[test]
fn coalesced_events_keep_the_subtree_but_stream_loss_requires_all_roots() {
    let (send, receive) = std::sync::mpsc::channel();
    let context = Arc::new(StreamContextInfo {
        active: AtomicBool::new(true),
        recursive_info: HashMap::from([(PathBuf::from("/watch"), true)]),
        event_handler: Arc::new(Mutex::new(move |event: Result<Event>| {
            send.send(event.unwrap()).unwrap();
        })),
    });
    let paths = [c"/watch/nested".as_ptr(), c"/".as_ptr(), c"/watch".as_ptr()];
    let flags = [0x101, 0x03, 0x05];
    let weak = Arc::downgrade(&context);
    for (path, flag) in paths.iter().zip(flags.iter()) {
        callback(ptr::null_mut(), ptr::from_ref(&weak).cast_mut().cast(), 1,
            ptr::from_ref(path).cast_mut().cast(), flag, ptr::null());
    }
    let local = receive.try_recv().unwrap();
    assert!(!local.need_rescan(), "local recovery must not mark the entire stream dirty");
    assert_eq!(local.paths, [PathBuf::from("/watch/nested")]);
    assert!(matches!(local.kind, EventKind::Other));
    for reason in ["FSEvents UserDropped", "FSEvents KernelDropped"] {
        assert_eq!(receive.try_recv().unwrap().rescan_reason, Some(reason));
    }
    assert!(receive.try_recv().is_err());
}

#[test]
fn watch_burst_delivers_one_event_per_created_file() {
    let (send, receive) = std::sync::mpsc::channel();
    let context = Arc::new(StreamContextInfo {
        active: AtomicBool::new(true),
        recursive_info: HashMap::from([(PathBuf::from("/watch"), true)]),
        event_handler: Arc::new(Mutex::new(move |event: Result<Event>| {
            send.send(event.unwrap()).unwrap();
        })),
    });
    let names: Vec<_> = (0..100)
        .map(|i| std::ffi::CString::new(format!("/watch/{i}")).unwrap())
        .collect();
    let paths: Vec<_> = names.iter().map(|name| name.as_ptr()).collect();
    let flags = [(StreamFlags::ITEM_CREATED
        | StreamFlags::ITEM_MODIFIED
        | StreamFlags::INODE_META_MOD
        | StreamFlags::IS_FILE)
        .bits(); 100];
    let weak = Arc::downgrade(&context);
    callback(
        ptr::null_mut(),
        ptr::from_ref(&weak).cast_mut().cast(),
        paths.len(),
        paths.as_ptr().cast_mut().cast(),
        flags.as_ptr(),
        ptr::null(),
    );
    let events: Vec<_> = receive.try_iter().collect();
    assert_eq!(events.len(), names.len());
    for (i, event) in events.iter().enumerate() {
        assert_eq!(event.paths, [PathBuf::from(format!("/watch/{i}"))]);
        assert_eq!(event.kind, EventKind::Create(CreateKind::File));
    }
}

#[test]
fn mixed_batch_skips_directory_metadata_but_preserves_file_changes_and_renames() {
    let (send, receive) = std::sync::mpsc::channel();
    let context = Arc::new(StreamContextInfo {
        active: AtomicBool::new(true),
        recursive_info: HashMap::from([(PathBuf::from("/watch"), true)]),
        event_handler: Arc::new(Mutex::new(move |event: Result<Event>| {
            send.send(event.unwrap()).unwrap();
        })),
    });
    let weak = Arc::downgrade(&context);
    let paths = [
        c"/watch/folder",
        c"/watch/photo",
        c"/watch/doc",
        c"/watch/moved",
    ]
    .map(|path| path.as_ptr());
    let flags = [
        StreamFlags::IS_DIR | StreamFlags::INODE_META_MOD,
        StreamFlags::IS_FILE | StreamFlags::ITEM_XATTR_MOD,
        StreamFlags::IS_FILE | StreamFlags::ITEM_MODIFIED | StreamFlags::INODE_META_MOD,
        StreamFlags::IS_DIR | StreamFlags::ITEM_RENAMED | StreamFlags::ITEM_CREATED,
    ]
    .map(|flags| flags.bits());
    callback(
        ptr::null_mut(),
        ptr::from_ref(&weak).cast_mut().cast(),
        paths.len(),
        paths.as_ptr().cast_mut().cast(),
        flags.as_ptr(),
        ptr::null(),
    );
    let kinds = [
        ModifyKind::Metadata(MetadataKind::Any),
        ModifyKind::Data(DataChange::Content),
        ModifyKind::Name(RenameMode::Any),
    ];
    for (name, kind) in ["photo", "doc", "moved"].into_iter().zip(kinds) {
        assert_eq!(
            receive.try_recv().unwrap(),
            Event::new(EventKind::Modify(kind)).add_path(PathBuf::from("/watch").join(name))
        );
    }
    assert!(receive.try_recv().is_err());
}

#[test]
fn native_file_stream_batches_bursts_and_keeps_immediate_first_delivery() {
    unsafe extern "C" {
        fn FSEventStreamCopyDescription(stream: fs::FSEventStreamRef) -> *const libc::c_void;
    }
    let directory = crate::temporary::tempdir().unwrap();
    let mut watcher = FsEventWatcher::new(|_| {}).unwrap();
    watcher
        .watch(directory.path(), RecursiveMode::Recursive)
        .unwrap();
    let stream = watcher.stream.as_ref().unwrap();
    let description =
        unsafe { OwnedCF::from_owned(FSEventStreamCopyDescription(stream.pointer)).unwrap() };
    let settings = unsafe { cf::cf_string(description.as_ptr()).unwrap() };
    assert!(
        settings.contains("latency = 200000 (microseconds)"),
        "{settings}"
    );
    let flags = fs::CREATE_FLAG_FILE_EVENTS | fs::CREATE_FLAG_NO_DEFER;
    assert!(
        settings.contains(&format!("flags = {flags:#010x}")),
        "{settings}"
    );
}
