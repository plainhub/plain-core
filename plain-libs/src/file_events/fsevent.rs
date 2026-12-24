use super::macos_ffi as fs;
use crate::file_events::event::*;
use crate::file_events::{Error, EventHandler, RecursiveMode, Result, Watcher};
use crate::platform::apple::queue::SerialQueue;
use crate::platform::apple_device as cf;
use crate::platform::apple_device::OwnedCF;
use std::collections::HashMap;
use std::ffi::CStr;
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::ptr;
use std::sync::{
    Arc, Mutex, Weak, mpsc,
    atomic::{AtomicBool, Ordering},
};

// Event flags are from fsevent-sys 4.1.0 (fsevent-sys/SOURCE.json).
bitflags::bitflags! {
  #[repr(C)]
  #[derive(Debug)]
  struct StreamFlags: u32 {
    const MUST_SCAN_SUBDIRS = 0x00000001;
    const USER_DROPPED = 0x00000002;
    const KERNEL_DROPPED = 0x00000004;
    const HISTORY_DONE = 0x00000010;
    const ROOT_CHANGED = 0x00000020;
    const MOUNT = 0x00000040;
    const UNMOUNT = 0x00000080;
    const ITEM_CREATED = 0x00000100;
    const ITEM_REMOVED = 0x00000200;
    const INODE_META_MOD = 0x00000400;
    const ITEM_RENAMED = 0x00000800;
    const ITEM_MODIFIED = 0x00001000;
    const FINDER_INFO_MOD = 0x00002000;
    const ITEM_CHANGE_OWNER = 0x00004000;
    const ITEM_XATTR_MOD = 0x00008000;
    const IS_FILE = 0x00010000;
    const IS_DIR = 0x00020000;
  }
}

pub struct FsEventWatcher {
    paths: OwnedCF,
    exclusions: Option<OwnedCF>,
    event_handler: Arc<Mutex<dyn EventHandler>>,
    stream: Option<EventStream>,
    recursive_info: HashMap<PathBuf, bool>,
}

// Controller mutations are exclusive; stop unschedules and drains its serial event queue before changing context.
unsafe impl Send for FsEventWatcher {}

fn translate_flags(flags: StreamFlags) -> Option<EventKind> {
    if flags.contains(StreamFlags::HISTORY_DONE) {
        return None;
    }
    if flags.contains(StreamFlags::ROOT_CHANGED) {
        return Some(EventKind::Modify(ModifyKind::Name(RenameMode::From)));
    }
    if flags.contains(StreamFlags::UNMOUNT) {
        return Some(EventKind::Remove(RemoveKind::Other));
    }
    if flags.contains(StreamFlags::MOUNT) {
        return Some(EventKind::Create(CreateKind::Other));
    }
    if flags.contains(StreamFlags::ITEM_RENAMED) {
        return Some(EventKind::Modify(ModifyKind::Name(RenameMode::Any)));
    }
    let directory = flags.contains(StreamFlags::IS_DIR);
    if flags.contains(StreamFlags::ITEM_REMOVED) {
        return Some(EventKind::Remove(if directory {
            RemoveKind::Folder
        } else if flags.contains(StreamFlags::IS_FILE) {
            RemoveKind::File
        } else {
            RemoveKind::Any
        }));
    }
    if flags.contains(StreamFlags::ITEM_CREATED) {
        return Some(EventKind::Create(if directory {
            CreateKind::Folder
        } else if flags.contains(StreamFlags::IS_FILE) {
            CreateKind::File
        } else {
            CreateKind::Any
        }));
    }
    if directory {
        return None;
    }
    if flags.contains(StreamFlags::ITEM_MODIFIED) {
        return Some(EventKind::Modify(ModifyKind::Data(DataChange::Content)));
    }
    flags
        .intersects(
            StreamFlags::INODE_META_MOD
                | StreamFlags::FINDER_INFO_MOD
                | StreamFlags::ITEM_CHANGE_OWNER
                | StreamFlags::ITEM_XATTR_MOD,
        )
        .then_some(EventKind::Modify(ModifyKind::Metadata(MetadataKind::Any)))
}

const BATCH_CAPACITY: usize = 256;

struct StreamContextInfo {
    batches: mpsc::SyncSender<Vec<Event>>,
    overflow: AtomicBool,
    active: AtomicBool,
    event_handler: Arc<Mutex<dyn EventHandler>>,
    recursive_info: HashMap<PathBuf, bool>,
}

impl StreamContextInfo {
    fn new(
        event_handler: Arc<Mutex<dyn EventHandler>>,
        recursive_info: HashMap<PathBuf, bool>,
    ) -> (Arc<Self>, mpsc::Receiver<Vec<Event>>) {
        let (batches, receive) = mpsc::sync_channel(BATCH_CAPACITY);
        let context = Arc::new(Self {
            batches,
            overflow: AtomicBool::new(false),
            active: AtomicBool::new(true),
            event_handler,
            recursive_info,
        });
        (context, receive)
    }

    fn deliver(&self, batch: Vec<Event>) {
        let mut handler = self
            .event_handler
            .lock()
            .expect("File watch event handler lock poisoned");
        for event in batch {
            if !self.active.load(Ordering::Acquire) {
                return;
            }
            handler.handle_event(Ok(event));
        }
        if self.overflow.swap(false, Ordering::AcqRel) {
            handler.handle_event(Ok(Event::rescan("native event batch queue is full")));
        }
    }
}

extern "C" fn retain_context(info: *const libc::c_void) -> *const libc::c_void {
    unsafe {
        Arc::increment_strong_count(info.cast::<Weak<StreamContextInfo>>());
    }
    info
}

extern "C" fn release_context(info: *const libc::c_void) {
    unsafe {
        Arc::decrement_strong_count(info.cast::<Weak<StreamContextInfo>>());
    }
}

type DispatchQueue = *mut libc::c_void;
static EVENT_QUEUE_KEY: u8 = 0;

unsafe extern "C" {
    fn dispatch_sync_f(
        queue: DispatchQueue,
        context: *mut libc::c_void,
        function: extern "C" fn(*mut libc::c_void),
    );
    fn dispatch_async_f(
        queue: DispatchQueue,
        context: *mut libc::c_void,
        function: extern "C" fn(*mut libc::c_void),
    );
    fn dispatch_queue_set_specific(
        queue: DispatchQueue,
        key: *const libc::c_void,
        context: *mut libc::c_void,
        destructor: Option<extern "C" fn(*mut libc::c_void)>,
    );
    fn dispatch_get_specific(key: *const libc::c_void) -> *mut libc::c_void;
}

impl SerialQueue {
    fn for_events() -> Result<Self> {
        let queue = Self::new(c"filesystem events")
            .ok_or_else(|| Error::generic("Cannot allocate native event queue"))?;
        unsafe {
            dispatch_queue_set_specific(
                queue.as_ptr(),
                (&EVENT_QUEUE_KEY as *const u8).cast(),
                queue.as_ptr(),
                None,
            );
        }
        Ok(queue)
    }

    fn is_current(&self) -> bool {
        unsafe { dispatch_get_specific((&EVENT_QUEUE_KEY as *const u8).cast()) == self.as_ptr() }
    }
}

struct EventStream {
    pointer: fs::FSEventStreamRef,
    queue: SerialQueue,
    started: bool,
    context: Arc<StreamContextInfo>,
}
extern "C" fn release_stream(context: *mut libc::c_void) {
    unsafe {
        fs::FSEventStreamRelease(context.cast());
    }
}

impl Drop for EventStream {
    fn drop(&mut self) {
        extern "C" fn drained(_: *mut libc::c_void) {}
        self.context.active.store(false, Ordering::Release);
        unsafe {
            if self.started {
                fs::FSEventStreamStop(self.pointer);
            }
            fs::FSEventStreamInvalidate(self.pointer);
            if self.queue.is_current() {
                // Release after this callback returns; synchronously waiting on its own queue would deadlock.
                dispatch_async_f(self.queue.as_ptr(), self.pointer.cast(), release_stream);
            } else {
                dispatch_sync_f(self.queue.as_ptr(), ptr::null_mut(), drained);
                fs::FSEventStreamRelease(self.pointer);
            }
        }
    }
}

fn native_watch_path(path: &Path) -> Result<OwnedCF> {
    let url = cf::cf_file_url(path).ok_or_else(|| {
        Error::generic("Cannot create native watch URL").add_path(path.to_owned())
    })?;
    unsafe {
        OwnedCF::from_owned(cf::CFURLCopyFileSystemPath(
            url.as_ptr(),
            cf::CF_URL_POSIX_PATH_STYLE,
        ))
    }
    .ok_or_else(|| Error::generic("Cannot create native watch path").add_path(path.to_owned()))
}

fn canonical_watch_path(path: &Path) -> std::io::Result<PathBuf> {
    let absolute = std::path::absolute(path)?;
    let mut existing = absolute.as_path();
    loop {
        match existing.canonicalize() {
            Ok(base) => return Ok(base.join(absolute.strip_prefix(existing).unwrap())),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                existing = existing.parent().ok_or(error)?;
            }
            Err(error) => return Err(error),
        }
    }
}

fn native_paths() -> Result<OwnedCF> {
    unsafe {
        OwnedCF::from_owned(fs::CFArrayCreateMutable(
            ptr::null(),
            0,
            &fs::kCFTypeArrayCallBacks,
        ))
    }
    .ok_or_else(|| Error::generic("Cannot allocate native watch paths"))
}

impl FsEventWatcher {
    pub fn with_exclusions(handler: impl EventHandler, excluded: &[PathBuf]) -> Result<Self> {
        let mut watcher = Self::new(handler)?;
        if !excluded.is_empty() {
            let paths = native_paths()?;
            // FSEventStreamSetExclusionPaths accepts at most eight directories.
            for path in excluded.iter().take(8) {
                let value = native_watch_path(path)?;
                unsafe { fs::CFArrayAppendValue(paths.as_ptr(), value.as_ptr()) };
            }
            watcher.exclusions = Some(paths);
        }
        Ok(watcher)
    }

    fn from_event_handler(event_handler: Arc<Mutex<dyn EventHandler>>) -> Result<Self> {
        Ok(Self {
            paths: native_paths()?,
            exclusions: None,
            event_handler,
            stream: None,
            recursive_info: HashMap::new(),
        })
    }

    fn watch_inner(&mut self, path: &Path, recursive_mode: RecursiveMode) -> Result<()> {
        self.stop();
        let result = self.append_path(path, recursive_mode);
        self.restart_after_update(result)
    }

    fn unwatch_inner(&mut self, path: &Path) -> Result<()> {
        self.stop();
        let result = self.remove_path(path);
        self.restart_after_update(result)
    }

    fn restart_after_update(&mut self, update: Result<()>) -> Result<()> {
        match (update, self.run()) {
            (Ok(()), restart) => restart,
            (Err(error), Ok(())) => Err(error),
            (Err(update), Err(restart)) => Err(Error::generic(&format!(
                "{update}; cannot restart native watcher: {restart}"
            ))),
        }
    }

    fn stop(&mut self) {
        drop(self.stream.take());
    }

    fn remove_path(&mut self, path: &Path) -> Result<()> {
        let canonical_path = canonical_watch_path(path)?;
        let cf_path = native_watch_path(&canonical_path)?;
        unsafe {
            let mut to_remove = Vec::new();
            for idx in 0..cf::CFArrayGetCount(self.paths.as_ptr()) {
                let item = cf::CFArrayGetValueAtIndex(self.paths.as_ptr(), idx);
                if fs::CFStringCompare(item, cf_path.as_ptr(), fs::CF_COMPARE_CASE_INSENSITIVE) == 0
                {
                    to_remove.push(idx);
                }
            }

            for idx in to_remove.iter().rev() {
                fs::CFArrayRemoveValueAtIndex(self.paths.as_ptr(), *idx);
            }
        }
        match self.recursive_info.remove(&canonical_path) {
            Some(_) => Ok(()),
            None => Err(Error::watch_not_found()),
        }
    }

    // https://github.com/thibaudgg/rb-fsevent/blob/master/ext/fsevent_watch/main.c
    fn append_path(&mut self, path: &Path, recursive_mode: RecursiveMode) -> Result<()> {
        let canonical_path = path.canonicalize()?;
        let cf_path = native_watch_path(&canonical_path)?;
        unsafe {
            fs::CFArrayAppendValue(self.paths.as_ptr(), cf_path.as_ptr());
        }
        self.recursive_info
            .insert(canonical_path, recursive_mode.is_recursive());
        Ok(())
    }

    fn run(&mut self) -> Result<()> {
        if unsafe { cf::CFArrayGetCount(self.paths.as_ptr()) } == 0 {
            return Ok(());
        }

        let queue = SerialQueue::for_events()?;
        let (context, batches) =
            StreamContextInfo::new(self.event_handler.clone(), self.recursive_info.clone());
        let worker = Arc::downgrade(&context);
        std::thread::Builder::new()
            .name("file-events".into())
            .spawn(move || {
                for batch in batches {
                    let Some(context) = worker.upgrade() else {
                        break;
                    };
                    context.deliver(batch);
                }
            })?;

        // The native stream can outlive invalidation, so its context must not own the Rust handler.
        let callback_context = Arc::new(Arc::downgrade(&context));
        let mut stream_context = fs::FSEventStreamContext {
            version: 0,
            info: Arc::as_ptr(&callback_context).cast_mut().cast(),
            retain: Some(retain_context),
            release: Some(release_context),
            copy_description: None,
        };

        let stream = unsafe {
            fs::FSEventStreamCreate(
                ptr::null(),
                callback,
                &mut stream_context,
                self.paths.as_ptr(),
                fs::EVENT_ID_SINCE_NOW,
                0.2,
                fs::CREATE_FLAG_FILE_EVENTS | fs::CREATE_FLAG_NO_DEFER,
            )
        };

        if stream.is_null() {
            return Err(Error::generic(
                "Cannot create native filesystem event stream",
            ));
        }
        unsafe {
            fs::FSEventStreamSetDispatchQueue(stream, queue.as_ptr());
        }
        let mut stream = EventStream {
            pointer: stream,
            queue,
            started: false,
            context,
        };
        if let Some(exclusions) = &self.exclusions
            && unsafe { fs::FSEventStreamSetExclusionPaths(stream.pointer, exclusions.as_ptr()) } == 0
        {
            log::warn!("FSEvents rejected native exclusions; index scope filtering remains active");
        }
        if unsafe { fs::FSEventStreamStart(stream.pointer) } == 0 {
            return Err(Error::generic(
                "Cannot start native filesystem event stream",
            ));
        }
        stream.started = true;
        self.stream = Some(stream);

        Ok(())
    }
}

extern "C" fn callback(
    _stream_ref: *const libc::c_void,
    info: *mut libc::c_void,
    num_events: libc::size_t,
    event_paths: *mut libc::c_void,
    event_flags: *const fs::FSEventStreamEventFlags,
    _event_ids: *const fs::FSEventStreamEventId,
) {
    let context = unsafe { &*info.cast::<Weak<StreamContextInfo>>() };
    let Some(info) = context.upgrade() else {
        return;
    };
    if num_events == 0 {
        return;
    }
    let paths = unsafe {
        std::slice::from_raw_parts(event_paths.cast::<*const libc::c_char>(), num_events)
    };
    let flags = unsafe { std::slice::from_raw_parts(event_flags, num_events) };
    let mut batch = Vec::with_capacity(num_events);
    let mut subtrees = Event::new(EventKind::Other);
    for (&path, &flags) in paths.iter().zip(flags) {
        if !info.active.load(Ordering::Acquire) {
            break;
        }
        let path = PathBuf::from(std::ffi::OsStr::from_bytes(
            unsafe { CStr::from_ptr(path) }.to_bytes(),
        ));
        let flags = StreamFlags::from_bits_retain(flags);
        if flags.intersects(StreamFlags::USER_DROPPED | StreamFlags::KERNEL_DROPPED) {
            let reason = if flags.contains(StreamFlags::KERNEL_DROPPED) {
                "FSEvents KernelDropped"
            } else {
                "FSEvents UserDropped"
            };
            batch.push(Event::rescan(reason));
            continue;
        }
        let watched = info.recursive_info.iter().any(|(root, recursive)| {
            path.starts_with(root)
                && (*recursive || &path == root || path.parent() == Some(root.as_path()))
        });
        if !watched {
            continue;
        }
        log::trace!("FSEvent: path = `{}`, flag = {:?}", path.display(), flags);
        if flags.contains(StreamFlags::MUST_SCAN_SUBDIRS) && !flags.contains(StreamFlags::HISTORY_DONE) {
            subtrees.paths.push(path);
            continue;
        }
        if let Some(kind) = translate_flags(flags) {
            batch.push(Event::new(kind).add_path(path));
        }
    }
    if !subtrees.paths.is_empty() {
        batch.push(subtrees);
    }
    if !batch.is_empty() && info.batches.try_send(batch).is_err() {
        info.overflow.store(true, Ordering::Release);
    }
}

impl Watcher for FsEventWatcher {
    fn new<F: EventHandler>(event_handler: F) -> Result<Self> {
        Self::from_event_handler(Arc::new(Mutex::new(event_handler)))
    }

    fn watch(&mut self, path: &Path, recursive_mode: RecursiveMode) -> Result<()> {
        self.watch_inner(path, recursive_mode)
    }

    fn unwatch(&mut self, path: &Path) -> Result<()> {
        self.unwatch_inner(path)
    }
}

impl Drop for FsEventWatcher {
    fn drop(&mut self) {
        self.stop();
    }
}

#[cfg(test)]
#[path = "../../../tests/plain-libs/unit/file_events/fsevent.rs"]
mod tests;
