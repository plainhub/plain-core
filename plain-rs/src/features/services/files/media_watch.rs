use crate::features::files::index_scope::Scope;
use crate::features::media::catalog_paths::{git_project_root, hidden_root, scan_excluded_root};
use super::catalog_scan::SCAN_BATCH_SIZE;
use std::collections::{BTreeSet, VecDeque};
use std::path::{Path, PathBuf};

use plain_libs::file_events::event::{EventKind, ModifyKind};
use plain_libs::file_events::{Event, RecursiveMode, Watcher};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Effect {
    Index,
    Forget,
    RescanSubtree,
    Ignore,
}

fn marker_parent(path: &Path) -> Option<&Path> {
    match path.file_name()?.to_str()? {
        ".git" | ".nomedia" => path.parent(),
        _ => None,
    }
}

pub(super) fn event_target<'a>(path: &'a Path, scope: Option<&Scope>) -> Option<&'a Path> {
    #[cfg(test)]
    tests::TARGET_CHECKS.set(tests::TARGET_CHECKS.get() + 1);
    let target = marker_parent(path).unwrap_or(path);
    if scope.is_some_and(|scope| !scope.contains(target)) {
        return None;
    }
    if path.ends_with(".git") {
        return watch_directory(target, None).then_some(target);
    }
    scan_excluded_root(target).is_none().then_some(target)
}

fn watch_directory(path: &Path, scope: Option<&Scope>) -> bool {
    scope.is_none_or(|scope| scope.contains_entry(path, true))
        && hidden_root(path).is_none()
        && git_project_root(path).is_none_or(|root| root == path && path.join(".git").exists())
}

pub fn effect_for(path: &Path, kind: &EventKind, is_excluded: bool) -> Effect {
    if path.file_name().and_then(|name| name.to_str()).is_none() {
        return Effect::Ignore;
    }
    if marker_parent(path).is_some() {
        return Effect::RescanSubtree;
    }
    match kind {
        EventKind::Create(_) => {
            if path.is_file() {
                if is_excluded {
                    Effect::Forget
                } else {
                    Effect::Index
                }
            } else if path.is_dir() {
                Effect::RescanSubtree
            } else {
                Effect::Ignore
            }
        }
        EventKind::Remove(_) | EventKind::Modify(ModifyKind::Name(_)) => {
            if path.is_dir() {
                Effect::RescanSubtree
            } else if path.is_file() && !is_excluded {
                Effect::Index
            } else {
                Effect::Forget
            }
        }
        EventKind::Modify(_) => {
            if path.is_file() {
                if is_excluded {
                    Effect::Forget
                } else {
                    Effect::Index
                }
            } else {
                Effect::Ignore
            }
        }
        _ => Effect::Ignore,
    }
}

fn completed_event(event: Event) -> Option<Event> {
    #[cfg(target_os = "linux")]
    let mut event = event;
    #[cfg(target_os = "linux")]
    {
        use plain_libs::file_events::event::{AccessKind, AccessMode, CreateKind};
        match event.kind {
            EventKind::Create(CreateKind::File) | EventKind::Modify(ModifyKind::Data(_)) => {
                return None;
            }
            EventKind::Access(AccessKind::Close(AccessMode::Write)) => {
                event.kind = EventKind::Modify(ModifyKind::Any);
            }
            EventKind::Access(_) => return None,
            _ => {}
        }
    }
    Some(event)
}

fn mark_for_reconciliation(dirty: &std::sync::atomic::AtomicBool, reason: &str) {
    if !dirty.swap(true, std::sync::atomic::Ordering::AcqRel) {
        log::warn!("File index watcher requires reconciliation: {reason}");
    }
}

pub struct WatcherHandle {
    task: tokio::task::JoinHandle<()>,
    stop: tokio::sync::watch::Sender<bool>,
    pub(super) ready: tokio::sync::watch::Receiver<bool>,
}

impl WatcherHandle {
    pub(super) async fn stop(mut self) -> Result<(), String> {
        self.stop.send_replace(true);
        (&mut self.task).await.map_err(|error| error.to_string())
    }
}

impl Drop for WatcherHandle {
    fn drop(&mut self) {
        self.stop.send_replace(true);
        self.task.abort();
    }
}

pub fn start<F, Pending>(
    roots: &[std::path::PathBuf],
    scope: Option<Scope>,
    on_event: F,
) -> Result<WatcherHandle, String>
where
    F: Fn(Event) -> Pending + Send + 'static,
    Pending: std::future::Future<Output = Result<(), String>> + Send + 'static,
{
    #[cfg(target_os = "macos")]
    let excluded = native_exclusions(roots, scope.as_ref());
    start_with_watcher(
        roots,
        scope,
        #[cfg(target_os = "macos")]
        move |handler| plain_libs::file_events::RecommendedWatcher::with_exclusions(handler, &excluded),
        #[cfg(not(target_os = "macos"))]
        plain_libs::file_events::recommended_watcher,
        on_event,
    )
}

#[cfg(target_os = "macos")]
fn native_exclusions(roots: &[std::path::PathBuf], scope: Option<&Scope>) -> Vec<std::path::PathBuf> {
    let Some(scope) = scope else { return Vec::new() };
    let paths = scope.defaults.excluded_directories.iter()
        .chain(&scope.exclusions)
        .map(Path::new)
        // Excluding /System also hides user files on /System/Volumes/Data.
        .filter(|path| !path.starts_with("/System"))
        .filter(|path| roots.iter().any(|root| path.starts_with(root) && *path != root))
        .filter(|path| path.canonicalize().is_ok_and(|canonical| canonical == *path))
        .map(Path::to_owned)
        .collect();
    plain_libs::filesystem::roots::prune_nested(paths, |_| false)
}

const QUEUE_CAPACITY: usize = 256;

#[derive(Default)]
struct PendingEvents {
    changes: VecDeque<VecDeque<Event>>,
    writes: BTreeSet<PathBuf>,
}

#[derive(Default)]
struct EventQueue {
    pending: std::sync::Mutex<PendingEvents>,
    ready: tokio::sync::Notify,
}

impl EventQueue {
    fn enqueue(&self, scope: Option<&Scope>, event: Event) -> Result<(), Event> {
        let Some(event) = completed_event(event) else {
            return Ok(());
        };
        let write = matches!(
            event.kind,
            EventKind::Modify(ModifyKind::Any | ModifyKind::Data(_) | ModifyKind::Metadata(_))
        ) && matches!(event.paths.as_slice(), [path] if marker_parent(path).is_none());
        if write
            && self
                .pending
                .lock()
                .expect("pending file events")
                .writes
                .contains(&event.paths[0])
        {
            return Ok(());
        }
        if !event.paths.is_empty()
            && !event
                .paths
                .iter()
                .any(|path| event_target(path, scope).is_some())
        {
            return Ok(());
        }
        let mut pending = self.pending.lock().expect("pending file events");
        let idle = pending.changes.is_empty() && pending.writes.is_empty();
        if write {
            if pending.writes.len() == QUEUE_CAPACITY * SCAN_BATCH_SIZE
                && !pending.writes.contains(&event.paths[0])
            {
                return Err(event);
            }
            pending.writes.extend(event.paths);
        } else {
            let full = pending.changes.len() == QUEUE_CAPACITY;
            match pending.changes.back_mut() {
                Some(batch) if batch.len() < SCAN_BATCH_SIZE => batch.push_back(event),
                _ if full => return Err(event),
                _ => pending.changes.push_back(VecDeque::from([event])),
            }
        }
        if idle {
            self.ready.notify_one();
        }
        Ok(())
    }

    fn take(&self) -> VecDeque<Event> {
        let mut pending = self.pending.lock().expect("pending file events");
        if let Some(batch) = pending.changes.pop_front() {
            return batch;
        }
        if pending.writes.is_empty() {
            return VecDeque::new();
        }
        let mut event = Event::new(EventKind::Modify(ModifyKind::Any));
        event.paths = std::iter::from_fn(|| pending.writes.pop_first())
            .take(SCAN_BATCH_SIZE)
            .collect();
        VecDeque::from([event])
    }

    async fn next(&self, batch: &mut VecDeque<Event>) -> Event {
        loop {
            if let Some(event) = batch.pop_front() {
                return event;
            }
            *batch = self.take();
            if batch.is_empty() {
                self.ready.notified().await;
            }
        }
    }
}

enum Scan {
    Full,
    Paths(std::collections::BTreeSet<std::path::PathBuf>),
    Change(Event),
}

#[derive(Default)]
struct ScanQueue {
    pending: std::cell::RefCell<std::collections::VecDeque<Scan>>,
    ready: tokio::sync::Notify,
}

impl ScanQueue {
    fn push(&self, mut event: Event) -> bool {
        if let [path] = event.paths.as_mut_slice()
            && event.kind != EventKind::Other
            && effect_for(path, &event.kind, false) == Effect::RescanSubtree
        {
            if marker_parent(path).is_some() {
                path.pop();
            }
            event.kind = EventKind::Other;
        }
        let mut pending = self.pending.borrow_mut();
        let scan = if event.kind == EventKind::Other {
            match pending.back_mut() {
                Some(Scan::Full) => return true,
                Some(Scan::Paths(paths)) => {
                    paths.extend(event.paths);
                    return paths.len() <= QUEUE_CAPACITY;
                }
                _ => Scan::Paths(event.paths.into_iter().collect()),
            }
        } else {
            Scan::Change(event)
        };
        if pending.len() >= QUEUE_CAPACITY {
            return false;
        }
        pending.push_back(scan);
        self.ready.notify_one();
        true
    }

    fn request_full_scan(&self) -> bool {
        let mut pending = self.pending.borrow_mut();
        pending.retain(|scan| !matches!(scan, Scan::Paths(_)));
        if pending.iter().any(|scan| matches!(scan, Scan::Full)) {
            return false;
        }
        pending.push_back(Scan::Full);
        self.ready.notify_one();
        true
    }

    async fn next(&self, roots: &[std::path::PathBuf]) -> Event {
        loop {
            if let Some(scan) = self.pending.borrow_mut().pop_front() {
                let paths = match scan {
                    Scan::Change(event) => return event,
                    Scan::Full => roots.to_vec(),
                    Scan::Paths(paths) => paths.into_iter().collect(),
                };
                return Event {
                    paths,
                    ..Event::new(EventKind::Other)
                };
            }
            self.ready.notified().await;
        }
    }
}

fn start_with_watcher<W, F, Pending>(
    roots: &[std::path::PathBuf],
    scope: Option<Scope>,
    create: impl FnOnce(
        Box<dyn FnMut(plain_libs::file_events::Result<Event>) + Send>,
    ) -> plain_libs::file_events::Result<W>,
    on_event: F,
) -> Result<WatcherHandle, String>
where
    W: Watcher + Send + 'static,
    F: Fn(Event) -> Pending + Send + 'static,
    Pending: std::future::Future<Output = Result<(), String>> + Send + 'static,
{
    use plain_libs::file_events::event::RenameMode;
    use std::sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    };
    use std::time::Duration;
    let runtime = tokio::runtime::Handle::try_current().map_err(|error| error.to_string())?;
    let events = Arc::new(EventQueue::default());
    let dirty = Arc::new(AtomicBool::new(false));
    let changed = Arc::new(tokio::sync::Notify::new());
    let overflow = dirty.clone();
    let wake = changed.clone();
    let incoming = events.clone();
    let event_scope = scope.clone();
    let mut watcher = create(Box::new(
        move |result: plain_libs::file_events::Result<Event>| match result {
            Ok(Event { rescan_reason: Some(reason), .. }) => {
                mark_for_reconciliation(&overflow, reason);
                wake.notify_one();
            }
            Ok(event) => {
                if incoming.enqueue(event_scope.as_ref(), event).is_err() {
                    mark_for_reconciliation(&overflow, "file event queue is full");
                    wake.notify_one();
                }
            }
            Err(error) => {
                log::warn!("Media watcher: {error}");
                overflow.store(true, Ordering::Release);
                wake.notify_one();
            }
        },
    ))
    .map_err(|error| error.to_string())?;
    let mut watched = std::collections::BTreeSet::new();
    let roots = roots.to_vec();
    let (stop, mut stopped) = tokio::sync::watch::channel(false);
    let (started, ready) = tokio::sync::watch::channel(false);
    let watch_stop = stopped.clone();
    let worker_runtime = runtime.clone();
    let task = runtime.spawn_blocking(move || worker_runtime.block_on(async move {
        let scans = ScanQueue::default();
        let reconcile = async {
            loop {
                let event = scans.next(&roots).await;
                if let Err(error) = on_event(event).await {
                    log::warn!("Media watcher reconciliation: {error}");
                    dirty.store(true, Ordering::Release);
                }
            }
        };
        let run = async {
            for root in &roots {
                if let Err(error) = watch_tree(&mut watcher, &mut watched, root, scope.as_ref(), &watch_stop) {
                    log::warn!("File watch source: {error}");
                    dirty.store(true, Ordering::Release);
                }
            }
            if *watch_stop.borrow() { return; }
            started.send_replace(true);
            let mut root_keys: Vec<_> = roots.iter().map(|root| root_key(root)).collect();
            for error in root_keys.iter().filter_map(|key| key.as_ref().err()) { log::warn!("File watch source: {error}"); }
            let mut refresh = tokio::time::interval(Duration::from_secs(60));
            refresh.tick().await;
            let mut batch = VecDeque::new();
            let mut pending: Vec<(Event, tokio::time::Instant)> = Vec::new();
            loop {
                if dirty.swap(false, Ordering::AcqRel) && scans.request_full_scan() {
                    for root in &roots {
                        if let Err(error) = watch_tree(&mut watcher, &mut watched, root, scope.as_ref(), &watch_stop) {
                            log::warn!("File watch reconciliation: {error}");
                            dirty.store(true, Ordering::Release);
                        }
                    }
                    if *watch_stop.borrow() { return; }
                }
                let deadline = pending.iter().map(|(_, deadline)| *deadline).min()
                    .unwrap_or_else(|| tokio::time::Instant::now() + Duration::from_secs(60));
                let event = tokio::select! {
                    _ = refresh.tick() => {
                        for (index, root) in roots.iter().enumerate() {
                            let key = root_key(root);
                            if key != root_keys[index] {
                                let stale: Vec<_> = watched.iter().filter(|path| path.starts_with(root)).cloned().collect();
                                for path in stale {
                                    if *watch_stop.borrow() { return; }
                                    if let Err(error) = watcher.unwatch(&path) {
                                        if !matches!(error.kind, plain_libs::file_events::ErrorKind::WatchNotFound | plain_libs::file_events::ErrorKind::PathNotFound) { log::warn!("File watch removal: {error}"); }
                                    }
                                    watched.remove(&path);
                                }
                                match watch_tree(&mut watcher, &mut watched, root, scope.as_ref(), &watch_stop) {
                                    Ok(()) => { root_keys[index] = key; },
                                    Err(error) => log::warn!("File watch reconnect: {error}"),
                                }
                                mark_for_reconciliation(&dirty, "watched root changed");
                            }
                        }
                        None
                    },
                    _ = changed.notified() => None,
                    _ = tokio::time::sleep(Duration::from_secs(5)), if dirty.load(Ordering::Acquire) => None,
                    _ = tokio::time::sleep_until(deadline), if !pending.is_empty() => {
                        let index = pending.iter().position(|(_, end)| *end <= tokio::time::Instant::now());
                        index.map(|index| { let mut event = pending.remove(index).0; event.kind = EventKind::Remove(plain_libs::file_events::event::RemoveKind::Any); event })
                    },
                    event = events.next(&mut batch) => Some(event),
                };
                let Some(event) = event else { continue };
                let mut needs_scan = event.kind == EventKind::Other;
                for path in &event.paths {
                    let is_directory = path.is_dir();
                    needs_scan |= is_directory || marker_parent(path).is_some();
                    let directory = if path.ends_with(".git") && !path.exists() {
                        path.parent()
                    } else if is_directory && !watched.contains(path) {
                        Some(path.as_path())
                    } else {
                        None
                    };
                    if let Some(directory) = directory
                        && let Err(error) = watch_tree(&mut watcher, &mut watched, directory, scope.as_ref(), &watch_stop)
                    {
                        log::warn!("File watch directory: {error}");
                        dirty.store(true, Ordering::Release);
                    }
                }
                if *watch_stop.borrow() { return; }
                if matches!(event.kind, EventKind::Modify(ModifyKind::Name(RenameMode::From))) {
                    if let Some(index) = pending.iter().position(|(current, _)| current.paths == event.paths) {
                        let expired = pending.remove(index).0;
                        if let Err(error) = on_event(expired).await { log::warn!("Media watcher: {error}"); dirty.store(true, Ordering::Release); }
                    }
                    pending.push((event, tokio::time::Instant::now() + Duration::from_secs(1)));
                    continue;
                }
                if matches!(event.kind, EventKind::Modify(ModifyKind::Name(RenameMode::Both))) {
                    pending.retain(|(current, _)| current.paths.first() != event.paths.first());
                }
                if needs_scan {
                    if !scans.push(event) {
                        mark_for_reconciliation(&dirty, "directory scan queue is full");
                    }
                } else if let Err(error) = on_event(event).await {
                    log::warn!("Media watcher: {error}");
                    dirty.store(true, Ordering::Release);
                }
            }
        };
        tokio::select! {
            biased;
            _ = stopped.wait_for(|stopped| *stopped) => {},
            _ = run => {},
            _ = reconcile => {},
        }
    }));
    Ok(WatcherHandle { task, stop, ready })
}

fn root_key(root: &Path) -> Result<Option<String>, String> {
    match plain_libs::utils::file_identity::key(root) {
        Ok(key) => Ok(key),
        Err(error)
            if matches!(
                error.kind(),
                std::io::ErrorKind::NotFound | std::io::ErrorKind::PermissionDenied
            ) =>
        {
            Ok(None)
        }
        Err(error) => Err(format!("{}: {error}", root.display())),
    }
}

fn watch_tree(
    watcher: &mut dyn Watcher,
    watched: &mut std::collections::BTreeSet<std::path::PathBuf>,
    root: &Path,
    scope: Option<&Scope>,
    stopped: &tokio::sync::watch::Receiver<bool>,
) -> Result<(), String> {
    if *stopped.borrow() || !root.is_dir() {
        return Ok(());
    }
    if cfg!(any(target_os = "macos", target_os = "windows")) {
        if !watched.iter().any(|path| root.starts_with(path)) && watch_directory(root, scope) {
            match watcher.watch(root, RecursiveMode::Recursive) {
                Ok(()) => {
                    watched.insert(root.to_owned());
                }
                Err(error) if matches!(&error.kind, plain_libs::file_events::ErrorKind::Io(error) if error.kind() == std::io::ErrorKind::PermissionDenied) =>
                    {}
                Err(error) => return Err(error.to_string()),
            }
        }
        return Ok(());
    }
    let mut pending = vec![root.to_owned()];
    let mut failure = None;
    while let Some(path) = pending.pop() {
        if *stopped.borrow() {
            return Ok(());
        }
        if !watch_directory(&path, scope) {
            continue;
        }
        if !watched.contains(&path) {
            match watcher.watch(&path, RecursiveMode::NonRecursive) {
                Ok(()) => {
                    watched.insert(path.clone());
                }
                Err(error)
                    if matches!(&error.kind,
                    plain_libs::file_events::ErrorKind::Io(error) if matches!(error.kind(), std::io::ErrorKind::PermissionDenied | std::io::ErrorKind::NotFound)) =>
                {
                    continue;
                }
                Err(error) => {
                    failure = Some(error.to_string());
                }
            }
        }
        if *stopped.borrow() {
            return Ok(());
        }
        if path.join(".git").exists() {
            continue;
        }
        match std::fs::read_dir(&path) {
            Ok(entries) => {
                for entry in entries {
                    if *stopped.borrow() {
                        return Ok(());
                    }
                    match entry.and_then(|entry| Ok((entry.file_type()?, entry.path()))) {
                        Ok((kind, path)) if kind.is_dir() => pending.push(path),
                        Ok(_) => {}
                        Err(error)
                            if matches!(
                                error.kind(),
                                std::io::ErrorKind::PermissionDenied | std::io::ErrorKind::NotFound
                            ) => {}
                        Err(error) => {
                            failure = Some(error.to_string());
                        }
                    }
                }
            }
            Err(error)
                if matches!(
                    error.kind(),
                    std::io::ErrorKind::PermissionDenied | std::io::ErrorKind::NotFound
                ) => {}
            Err(error) => {
                failure = Some(error.to_string());
            }
        }
    }
    failure.map_or(Ok(()), Err)
}

#[cfg(test)]
#[path = "../../../../../tests/plain-rs/unit/features/services/files/media_watch.rs"]
pub(super) mod tests;
