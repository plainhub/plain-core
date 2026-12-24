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
    let (context, _batches) = StreamContextInfo::new(
        Arc::new(Mutex::new(Handler(drops.clone()))), HashMap::new(),
    );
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
    let (batches, receive) = mpsc::sync_channel(1);
    let context = Arc::<StreamContextInfo>::new_cyclic(|weak| {
        let weak = weak.clone();
        let calls = calls.clone();
        StreamContextInfo {
            batches,
            overflow: AtomicBool::new(false),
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
    context.deliver(receive.try_recv().unwrap());
    assert_eq!(calls.load(Ordering::SeqCst), 1);
    assert_eq!(Arc::strong_count(&context), 1);
}

#[test]
fn empty_native_batch_does_not_read_null_event_arrays() {
    let (context, _batches) = StreamContextInfo::new(Arc::new(Mutex::new(|_| {})), HashMap::new());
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

fn watch_batches() -> (Arc<StreamContextInfo>, mpsc::Receiver<Vec<Event>>) {
    StreamContextInfo::new(
        Arc::new(Mutex::new(|_| {})),
        HashMap::from([(PathBuf::from("/watch"), true)]),
    )
}

#[test]
fn coalesced_events_keep_the_subtree_but_stream_loss_requires_all_roots() {
    let (context, receive) = watch_batches();
    let paths = [c"/watch/nested".as_ptr(), c"/".as_ptr(), c"/watch".as_ptr()];
    let flags = [0x101, 0x03, 0x05];
    let weak = Arc::downgrade(&context);
    for (path, flag) in paths.iter().zip(flags.iter()) {
        callback(ptr::null_mut(), ptr::from_ref(&weak).cast_mut().cast(), 1,
            ptr::from_ref(path).cast_mut().cast(), flag, ptr::null());
    }
    let mut events = receive.try_iter().flatten();
    let local = events.next().unwrap();
    assert!(!local.need_rescan(), "local recovery must not mark the entire stream dirty");
    assert_eq!(local.paths, [PathBuf::from("/watch/nested")]);
    assert!(matches!(local.kind, EventKind::Other));
    for reason in ["FSEvents UserDropped", "FSEvents KernelDropped"] {
        assert_eq!(events.next().unwrap().rescan_reason, Some(reason));
    }
    assert!(events.next().is_none());
    assert!(receive.try_recv().is_err());
}

#[test]
fn stream_loss_keeps_valid_changes_in_the_same_callback() {
    let (context, receive) = watch_batches();
    let paths = [c"/", c"/watch/new", c"/watch/moved", c"/watch/gone"].map(|path| path.as_ptr());
    let flags = [
        StreamFlags::MUST_SCAN_SUBDIRS | StreamFlags::USER_DROPPED,
        StreamFlags::IS_FILE | StreamFlags::ITEM_CREATED,
        StreamFlags::IS_FILE | StreamFlags::ITEM_RENAMED,
        StreamFlags::IS_FILE | StreamFlags::ITEM_REMOVED,
    ]
    .map(|flags| flags.bits());
    let weak = Arc::downgrade(&context);
    callback(
        ptr::null_mut(),
        ptr::from_ref(&weak).cast_mut().cast(),
        paths.len(),
        paths.as_ptr().cast_mut().cast(),
        flags.as_ptr(),
        ptr::null(),
    );
    let mut batch = receive.try_recv().unwrap().into_iter();
    assert_eq!(
        batch.next().unwrap().rescan_reason,
        Some("FSEvents UserDropped")
    );
    let changes = batch.collect::<Vec<_>>();
    assert_eq!(
        changes,
        [
            Event::new(EventKind::Create(CreateKind::File)).add_path("/watch/new".into()),
            Event::new(EventKind::Modify(ModifyKind::Name(RenameMode::Any)))
                .add_path("/watch/moved".into()),
            Event::new(EventKind::Remove(RemoveKind::File)).add_path("/watch/gone".into()),
        ]
    );
}

#[test]
fn watch_burst_delivers_one_event_per_created_file() {
    let (context, receive) = watch_batches();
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
    let events = receive.try_recv().unwrap();
    assert_eq!(events.len(), names.len());
    for (i, event) in events.iter().enumerate() {
        assert_eq!(event.paths, [PathBuf::from(format!("/watch/{i}"))]);
        assert_eq!(event.kind, EventKind::Create(CreateKind::File));
    }
}

#[test]
fn mixed_batch_skips_directory_metadata_but_preserves_file_changes_and_renames() {
    let (context, receive) = watch_batches();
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
    let mut events = receive.try_recv().unwrap().into_iter();
    let kinds = [
        ModifyKind::Metadata(MetadataKind::Any),
        ModifyKind::Data(DataChange::Content),
        ModifyKind::Name(RenameMode::Any),
    ];
    for (name, kind) in ["photo", "doc", "moved"].into_iter().zip(kinds) {
        assert_eq!(
            events.next().unwrap(),
            Event::new(EventKind::Modify(kind)).add_path(PathBuf::from("/watch").join(name))
        );
    }
    assert!(events.next().is_none());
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

#[test]
fn native_callback_hands_off_batches_in_order_to_a_single_worker() {
    let root = crate::temporary::tempdir().unwrap();
    let root_path = root.path().canonicalize().unwrap();
    let path = std::ffi::CString::new(root_path.join("item").as_os_str().as_bytes()).unwrap();
    let (send, receive) = std::sync::mpsc::channel();
    let mut watcher = FsEventWatcher::new(move |event: Result<Event>| {
        send.send((std::thread::current().id(), event.unwrap().kind))
            .unwrap();
    })
    .unwrap();
    watcher.watch(&root_path, RecursiveMode::Recursive).unwrap();
    let weak = Arc::downgrade(&watcher.stream.as_ref().unwrap().context);
    for flag in [StreamFlags::ITEM_CREATED, StreamFlags::ITEM_REMOVED] {
        let paths = [path.as_ptr()];
        let flags = [(flag | StreamFlags::IS_FILE).bits()];
        callback(
            ptr::null_mut(),
            ptr::from_ref(&weak).cast_mut().cast(),
            paths.len(),
            paths.as_ptr().cast_mut().cast(),
            flags.as_ptr(),
            ptr::null(),
        );
    }
    let next = || {
        receive
            .recv_timeout(std::time::Duration::from_secs(5))
            .unwrap()
    };
    let (worker, kind) = next();
    assert_eq!(kind, EventKind::Create(CreateKind::File));
    assert_eq!(next(), (worker, EventKind::Remove(RemoveKind::File)));
    assert_ne!(worker, std::thread::current().id());
}

#[test]
fn overflowing_native_batches_keep_accepted_events_and_report_loss_once() {
    let (send, events) = mpsc::channel();
    let (context, batches) = StreamContextInfo::new(
        Arc::new(Mutex::new(send)),
        HashMap::from([(PathBuf::from("/watch"), true)]),
    );
    let weak = Arc::downgrade(&context);
    let paths = [c"/watch/file".as_ptr()];
    let flags = [(StreamFlags::ITEM_REMOVED | StreamFlags::IS_FILE).bits()];
    for _ in 0..2 * BATCH_CAPACITY {
        callback(
            ptr::null_mut(),
            ptr::from_ref(&weak).cast_mut().cast(),
            paths.len(),
            paths.as_ptr().cast_mut().cast(),
            flags.as_ptr(),
            ptr::null(),
        );
    }
    for batch in batches.try_iter() {
        context.deliver(batch);
    }
    let (losses, accepted): (Vec<_>, Vec<_>) = events
        .try_iter()
        .map(Result::unwrap)
        .partition(Event::need_rescan);
    assert_eq!(losses.len(), 1);
    assert_eq!(accepted.len(), BATCH_CAPACITY);
    assert!(
        accepted
            .iter()
            .all(|event| event.kind == EventKind::Remove(RemoveKind::File))
    );
}
