use crate::runtime::Runtime as CoreRuntime;
mod disk_cache;
mod queue;
#[cfg(feature = "runtime-media")]
mod backfill;

use bytes::Bytes;
use plain_libs::utils::http::TaggedBytes;
use disk_cache::DiskCache;
pub(crate) use queue::Generation;
use queue::{Job, Queue};
use serde::Deserialize;
use plain_libs::serde_json::json;
use sha2::{Digest, Sha256};
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
};
use tokio::sync::{Semaphore, oneshot};

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[derive(Clone)]
pub struct Request {
    pub path: String,
    pub width: u32,
    pub height: u32,
    pub center_crop: bool,
    #[serde(skip)]
    pub short_edge: Option<u32>,
    #[serde(rename = "mediaId")]
    pub file_id: String,
    pub file_name: String,
    #[serde(skip)]
    pub access_order: Option<u64>,
}
pub(crate) const THUMBNAIL_SIZE: u32 = 256;
const LOOKUP_LIMIT: usize = 320;

pub struct Thumbnails {
    pub(super) queue: Queue,
    disk_cache: Arc<DiskCache>,
    disk_task: Mutex<Option<tokio::task::JoinHandle<()>>>,
    dispatcher: Mutex<Option<tokio::task::JoinHandle<()>>>,
    #[cfg(feature = "runtime-media")]
    backfill: Mutex<Option<tokio::task::JoinHandle<()>>>,
    #[cfg(feature = "runtime-media")]
    backfill_ready: tokio::sync::Notify,
    lookups: Arc<Semaphore>,
    next_access: std::sync::atomic::AtomicU64,
    #[cfg(any(test, feature = "test-seams"))]
    pub(super) cache_bytes_written: std::sync::atomic::AtomicU64,
    #[cfg(feature = "media")]
    hot: plain_libs::media::thumbnails::lru::ThumbLru,
    #[cfg(any(test, feature = "test-seams"))]
    cache_reads: std::sync::atomic::AtomicUsize,
    #[cfg(test)]
    cache_keys: std::sync::atomic::AtomicUsize,
    outputs: Mutex<HashMap<String, oneshot::Sender<Vec<u8>>>>,
    #[cfg(any(test, feature = "test-seams"))]
    pub native_decodes: std::sync::atomic::AtomicUsize,
    #[cfg(any(test, feature = "test-seams"))]
    pub decode_gate: Mutex<Option<std::sync::Arc<Semaphore>>>,
}
impl Thumbnails {
    pub(crate) fn new() -> Self {
        #[cfg(feature = "media")]
        plain_libs::media::thumbnails::admission::initialize_with_memory(|| {
            #[cfg(not(target_os = "ios"))]
            {
                let mut system = plain_libs::system_metrics::System::new();
                system.refresh_memory();
                system.total_memory()
            }
            #[cfg(target_os = "ios")]
            {
                plain_libs::platform::apple_device::total_memory()
                    .unwrap_or(0)
                    .max(0) as u64
            }
        });
        Self {
            queue: Queue::default(),
            disk_cache: Arc::new(DiskCache::new(disk_cache::LIMIT)),
            disk_task: Mutex::new(None),
            dispatcher: Mutex::new(None),
            #[cfg(feature = "runtime-media")]
            backfill: Mutex::new(None),
            #[cfg(feature = "runtime-media")]
            backfill_ready: tokio::sync::Notify::new(),
            lookups: Arc::new(Semaphore::new(LOOKUP_LIMIT)),
            next_access: std::sync::atomic::AtomicU64::new(1),
            #[cfg(any(test, feature = "test-seams"))]
            cache_bytes_written: std::sync::atomic::AtomicU64::new(0),
            #[cfg(feature = "media")]
            hot: plain_libs::media::thumbnails::lru::ThumbLru::new(128 * 1024 * 1024, 4096),
            #[cfg(any(test, feature = "test-seams"))]
            cache_reads: std::sync::atomic::AtomicUsize::new(0),
            #[cfg(test)]
            cache_keys: std::sync::atomic::AtomicUsize::new(0),
            outputs: Mutex::new(HashMap::new()),
            #[cfg(any(test, feature = "test-seams"))]
            native_decodes: std::sync::atomic::AtomicUsize::new(0),
            #[cfg(any(test, feature = "test-seams"))]
            decode_gate: Mutex::new(None),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct SourceVersion {
    size: u64,
    modified: std::time::SystemTime,
}

impl SourceVersion {
    fn read(metadata: &std::fs::Metadata) -> Result<Self, String> {
        Ok(Self {
            size: metadata.len(),
            modified: metadata.modified().map_err(|error| error.to_string())?,
        })
    }

    fn matches(self, metadata: std::io::Result<std::fs::Metadata>) -> Result<bool, String> {
        match metadata {
            Ok(current) => Ok(current.is_file() && Self::read(&current)? == self),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(false),
            Err(error) => Err(error.to_string()),
        }
    }
}

impl Thumbnails {
    fn cache_key(&self, request: &Request, source: SourceVersion) -> String {
        #[cfg(test)]
        self.cache_keys.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let system =
            crate::features::services::images::thumbnail_decoder::uses_system_thumbnail(request);
        let input = json!([
            request.path,
            source.size,
            format!("{:?}", source.modified),
            request.width,
            request.height,
            request.center_crop,
            if system { &request.file_id } else { "" },
            if system { &request.file_name } else { "" },
            request.short_edge,
        ])
        .to_string();
        plain_libs::utils::hex::bytes_to_hex(&Sha256::digest(input.as_bytes()))
    }
}

fn validate_output(bytes: &[u8]) -> Result<(), String> {
    if bytes.is_empty() || bytes.len() > 32 * 1024 * 1024 {
        return Err("invalid thumbnail output size".into());
    }
    Ok(())
}

async fn decode(
    state: &CoreRuntime,
    request: &Request,
) -> Result<Option<Bytes>, String> {
    let rust_still = super::thumbnail_decoder::uses_rust_still_decoder(request);
    let sdk = state.file_platform.uses_sdk();
    let video = sdk && cfg!(feature = "media") && matches!(
        plain_libs::utils::mime::mime_from_ext(&request.path),
        "video/mp4" | "video/quicktime"
    );
    if rust_still || !sdk || video {
        #[cfg(any(test, feature = "test-seams"))]
        state
            .thumbnails
            .native_decodes
            .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        #[cfg(any(test, feature = "test-seams"))]
        {
            let gate = state.thumbnails.decode_gate.lock().unwrap().clone();
            if let Some(gate) = gate {
                gate.acquire()
                    .await
                    .map_err(|error| error.to_string())?
                    .forget();
            }
        }
        #[cfg(feature = "media")]
        let bytes = if rust_still {
            plain_libs::media::thumbnails::generate_still(
                &request.path, request.width, request.height, request.short_edge,
            )
            .await
            .map_err(|error| error.to_string())?
        } else {
            match plain_libs::media::thumbnails::render(
                &request.path,
                request.width,
                request.height,
                request.center_crop,
                request.short_edge,
            )
            .await
            {
                Ok(bytes) => Some(bytes),
                Err(error) if video && error.downcast_ref::<std::io::Error>()
                    .is_some_and(|cause| cause.kind() == std::io::ErrorKind::InvalidData) => {
                    return decode_system(state, request).await;
                }
                Err(error) => return Err(error.to_string()),
            }
        };
        #[cfg(not(feature = "media"))]
        let bytes = crate::features::services::images::thumbnail_decoder::native(request)
            .await?
            .map(Bytes::from);
        if let Some(bytes) = bytes.as_ref() {
            validate_output(bytes)?;
        }
        return Ok(bytes);
    }
    decode_system(state, request).await
}

async fn decode_system(state: &CoreRuntime, request: &Request) -> Result<Option<Bytes>, String> {
    let system = super::thumbnail_decoder::uses_system_thumbnail(request);
    let bytes = match decode_sdk(state, request, system).await? {
        None if system => decode_sdk(state, request, false).await?,
        bytes => bytes,
    };
    match (request.short_edge, bytes) {
        (Some(short), Some(bytes)) => {
            validate_output(&bytes)?;
            let long = request.width;
            tokio::task::spawn_blocking(move || {
                plain_libs::media::image_io::limit_thumbnail_short_edge(bytes, short, long)
                    .map(|bytes| Some(Bytes::from(bytes)))
            })
            .await
            .map_err(|error| error.to_string())?
        }
        (_, bytes) => Ok(bytes.map(Bytes::from)),
    }
}

async fn decode_sdk(
    state: &CoreRuntime,
    request: &Request,
    system: bool,
) -> Result<Option<Vec<u8>>, String> {
    let token = plain_libs::utils::uuid::Uuid::new_v4().into_string();
    let (sender, mut receiver) = oneshot::channel();
    state
        .thumbnails
        .outputs
        .lock()
        .unwrap()
        .insert(token.clone(), sender);
    let _output = Output {
        service: &state.thumbnails,
        token: token.clone(),
    };
    let mut stop = state.stop.clone();
    let result = tokio::select! {
        _ = stop.wait_for(|value| *value) => return Err("Rust core stopped".into()),
        result = state.host.call_wait("thumbnailDecode", json!({"outputToken":token,"path":request.path,"width":request.width,"height":request.height,"centerCrop":request.center_crop,"mediaId":if system { &request.file_id }else{""},"fileName":request.file_name})) => result?,
    };
    if result.is_null() {
        return Ok(None);
    }
    if result.as_bool() != Some(true) {
        return Err("invalid thumbnail receipt".into());
    }
    let bytes = receiver
        .try_recv()
        .map_err(|_| "missing thumbnail output")?;
    if bytes.is_empty() {
        return Err("empty thumbnail output".into());
    }
    Ok(Some(bytes))
}
struct Output<'a> {
    service: &'a Thumbnails,
    token: String,
}
impl Drop for Output<'_> {
    fn drop(&mut self) {
        self.service.outputs.lock().unwrap().remove(&self.token);
    }
}
impl Thumbnails {
    pub(super) fn workers(&self) -> usize {
        #[cfg(feature = "media")]
        {
            plain_libs::media::thumbnails::admission::global().workers()
        }
        #[cfg(not(feature = "media"))]
        {
            plain_libs::media::thumbnail_limits::workers(
                std::thread::available_parallelism().map_or(1, |n| n.get()),
            )
        }
    }

    pub fn submit(&self, token: &str, bytes: Vec<u8>) -> Result<(), String> {
        validate_output(&bytes)?;
        self.outputs
            .lock()
            .unwrap()
            .remove(token)
            .ok_or("thumbnail output expired")?
            .send(bytes)
            .map_err(|_| "thumbnail output canceled".into())
    }

    pub fn next_access_order(&self) -> u64 {
        self.next_access
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed)
    }

    pub async fn get(
        &self,
        state: &CoreRuntime,
        mut request: Request,
    ) -> Result<Option<Bytes>, Error> {
        if request.short_edge.is_none()
            && (1..1024).contains(&request.width)
            && (1..1024).contains(&request.height)
        {
            request.width = THUMBNAIL_SIZE;
            request.height = THUMBNAIL_SIZE;
        }
        Ok(self.get_exact(state, request).await?.map(TaggedBytes::into_bytes))
    }

    pub(crate) async fn photo(
        &self,
        path: String,
        edge: u32,
        access_order: u64,
    ) -> Result<Option<TaggedBytes>, Error> {
        // PhotoKit owns access control and caching for Photos assets. Reuse
        // the work queue without persisting a second cache of private photos.
        let key = format!("photo:{edge}:{path}");
        let request = Request {
            path,
            width: edge,
            height: edge,
            center_crop: false,
            short_edge: None,
            file_id: String::new(),
            file_name: String::new(),
            access_order: None,
        };
        self.queue.submit(Job::Photo { key, request }, access_order).await.map_err(Error)
    }

    pub(crate) async fn get_exact(
        &self,
        state: &CoreRuntime,
        mut request: Request,
    ) -> Result<Option<TaggedBytes>, Error> {
        let access_order = request
            .access_order
            .take()
            .unwrap_or_else(|| self.next_access_order());
        let mut stop = state.stop.clone();
        tokio::select! {
            _ = stop.wait_for(|value| *value) => Err(Error("Rust core stopped".into())),
            result = self.get_inner(state, request, access_order) => result.map_err(Error),
        }
    }

    async fn get_inner(
        &self,
        state: &CoreRuntime,
        mut request: Request,
        access_order: u64,
    ) -> Result<Option<TaggedBytes>, String> {
        if request.width == 0 || request.height == 0 || !Path::new(&request.path).is_absolute() {
            return Err("positive thumbnail dimensions and absolute path required".into());
        }
        if plain_libs::utils::mime::mime_from_ext(&request.path).starts_with("image/") {
            request.center_crop = false;
        }
        let lookup = self
            .lookups
            .clone()
            .acquire_owned()
            .await
            .map_err(|error| error.to_string())?;
        let thumbnails = state.thumbnails.clone();
        let cache_dir = state.cache.thumbnails();
        let Some((job, bytes)) = tokio::task::spawn_blocking(move || {
            let _lookup = lookup;
            let canonical = match std::fs::canonicalize(&request.path) {
                Ok(path) => path,
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
                Err(error) => return Err(error.to_string()),
            };
            request.path = canonical.to_string_lossy().into_owned();
            let metadata = std::fs::metadata(&request.path).map_err(|error| error.to_string())?;
            if !metadata.is_file() {
                return Err("regular thumbnail source required".into());
            }
            let file = std::fs::File::open(&request.path).map_err(|error| error.to_string())?;
            let source = SourceVersion::read(&metadata)?;
            let key = thumbnails.cache_key(&request, source);
            let cached = cache_dir.join(format!(
                "{key}.{}",
                if plain_libs::utils::mime::mime_from_ext(&request.path) == "image/png" {
                    "png"
                } else {
                    "jpg"
                }
            ));
            let bytes = thumbnails.cached_bytes(&cached)?;
            #[cfg(feature = "media")]
            let bytes = if bytes.is_none() {
                plain_libs::media::thumbnails::read_original_thumbnail(
                    &file,
                    source.size,
                    request.width,
                    request.height,
                    request.short_edge,
                )
                .map_err(|error| error.to_string())?
                .map(TaggedBytes::new)
            } else {
                bytes
            };
            drop(file);
            if bytes.is_some() && !source.matches(std::fs::metadata(&request.path))? {
                return Ok(None);
            }
            Ok(Some((Generation { request, key, cached, source }, bytes)))
        })
        .await
        .map_err(|error| error.to_string())??
        else {
            return Ok(None);
        };
        if bytes.is_some() {
            return Ok(bytes);
        }
        self.queue.submit(Job::Thumbnail(job), access_order).await
    }

    async fn generate(state: &CoreRuntime, job: &Generation) -> Result<Option<TaggedBytes>, String> {
        let Generation { request, cached, source, .. } = job;
        let cached_for_io = cached.clone();
        let thumbnails = state.thumbnails.clone();
        let bytes = tokio::task::spawn_blocking(move || thumbnails.cached_bytes(&cached_for_io))
            .await
            .map_err(|error| error.to_string())??;
        if let Some(bytes) = bytes {
            return Ok(source.matches(tokio::fs::metadata(&request.path).await)?.then_some(bytes));
        }
        let Some(bytes) = decode(state, request).await? else {
            return Ok(None);
        };
        if !source.matches(tokio::fs::metadata(&request.path).await)? {
            return Ok(None);
        }
        let hot_key = cached.clone();
        let cached = cached.with_extension(if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
            "png"
        } else {
            "jpg"
        });
        if let Ok(guard) = state.cache_changes.clone().try_read_owned()
            && let Some(reservation) = state.thumbnails.disk_cache.reserve(cached, bytes.len() as u64)
        {
            let stored = bytes.clone();
            match tokio::task::spawn_blocking(move || {
                let _guard = guard;
                reservation.persist(&stored)
            }).await {
                Ok(Ok(())) => {
                    #[cfg(any(test, feature = "test-seams"))]
                    state.thumbnails.cache_bytes_written.fetch_add(
                        bytes.len() as u64, std::sync::atomic::Ordering::Relaxed,
                    );
                }
                Ok(Err(error)) => log::warn!("Unable to cache a thumbnail: {error}"),
                Err(error) => log::warn!("Thumbnail cache write did not finish: {error}"),
            }
        }
        let bytes = TaggedBytes::new(bytes);
        #[cfg(feature = "media")]
        state.thumbnails.hot.put(hot_key, bytes.clone());
        #[cfg(not(feature = "media"))]
        let _ = hot_key;
        Ok(Some(bytes))
    }

    #[cfg(any(test, feature = "test-seams"))]
    pub fn pending_requests(&self) -> usize {
        self.queue.waiting()
    }

    pub(crate) fn start(state: CoreRuntime) {
        let service = state.thumbnails.clone();
        *service.disk_task.lock().unwrap() = Some(tokio::spawn(DiskCache::run(state.clone())));
        #[cfg(feature = "runtime-media")]
        {
            *service.backfill.lock().unwrap() = Some(tokio::spawn(backfill::run(state.clone())));
        }
        *service.dispatcher.lock().unwrap() = Some(tokio::spawn(Queue::run(state)));
    }

    #[cfg(feature = "runtime-media")]
    pub(crate) fn schedule_backfill(&self) {
        self.backfill_ready.notify_one();
    }

    pub(crate) fn cache_cleared(&self) {
        self.disk_cache.reset();
        #[cfg(feature = "media")]
        self.hot.clear();
    }

    pub async fn shutdown(&self) {
        #[cfg(feature = "runtime-media")]
        {
            let task = self.backfill.lock().unwrap().take();
            if let Some(task) = task {
                task.await.expect("thumbnail hash worker panicked");
            }
        }
        let task = self.dispatcher.lock().unwrap().take();
        if let Some(task) = task {
            task.await.expect("thumbnail dispatcher panicked");
        }
        let task = self.disk_task.lock().unwrap().take();
        if let Some(task) = task {
            task.await.expect("thumbnail cache maintenance panicked");
        }
    }
}
#[derive(Debug)]
pub struct Error(String);
impl std::fmt::Display for Error {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(&self.0)
    }
}
impl std::error::Error for Error {}
impl Thumbnails {
    fn cached_bytes(&self, path: &PathBuf) -> Result<Option<TaggedBytes>, String> {
        #[cfg(feature = "media")]
        if let Some(bytes) = self.hot.get(path) {
            return Ok(Some(bytes));
        }
        let alternate =
            path.with_extension(if path.extension().is_some_and(|value| value == "png") {
                "jpg"
            } else {
                "png"
            });
        for candidate in [path, &alternate] {
            #[cfg(any(test, feature = "test-seams"))]
            self.cache_reads
                .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            match std::fs::read(candidate) {
                Ok(bytes) if !bytes.is_empty() => {
                    let bytes = TaggedBytes::new(bytes);
                    #[cfg(feature = "media")]
                    self.hot.put(path.clone(), bytes.clone());
                    return Ok(Some(bytes));
                }
                Ok(_) => {}
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
                Err(error) => return Err(error.to_string()),
            }
        }
        Ok(None)
    }
}
#[cfg(test)]
#[path = "../../../../../tests/plain-rs/unit/features/services/images/thumbnails.rs"]
mod tests;
