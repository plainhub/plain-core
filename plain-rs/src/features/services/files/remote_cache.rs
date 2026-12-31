use futures_util::{Stream, StreamExt};
use plain_libs::protocols::http_client;
use sha2::{Digest, Sha256};
use std::{
    path::{Path, PathBuf},
    sync::OnceLock,
    time::Duration,
};
use tokio::{
    io::AsyncWriteExt,
    sync::{Semaphore, watch},
};

pub const DOWNLOAD_CONCURRENCY: usize = 4;

#[derive(Clone, Copy, Default, PartialEq, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum DownloadAction {
    #[default]
    Resume,
    Pause,
    Cancel,
}

#[derive(Clone)]
pub struct DownloadControl(watch::Sender<DownloadAction>);

impl Default for DownloadControl {
    fn default() -> Self {
        Self(watch::channel(DownloadAction::default()).0)
    }
}

impl DownloadControl {
    pub fn set(&self, action: DownloadAction) {
        self.0.send_if_modified(|current| {
            if *current == DownloadAction::Cancel || *current == action {
                return false;
            }
            *current = action;
            true
        });
    }

    pub fn canceled(&self) -> bool {
        *self.0.borrow() == DownloadAction::Cancel
    }

    pub async fn wait_running(&self) -> Result<(), String> {
        if *self.0.borrow() == DownloadAction::Pause {
            let _ = self
                .0
                .subscribe()
                .wait_for(|state| *state != DownloadAction::Pause)
                .await;
        }
        if self.canceled() {
            Err("Download canceled".into())
        } else {
            Ok(())
        }
    }

    pub async fn wait_canceled(&self) {
        let _ = self
            .0
            .subscribe()
            .wait_for(|state| *state == DownloadAction::Cancel)
            .await;
    }
}

pub struct DownloadSlot<'a> {
    control: Option<&'a DownloadControl>,
    _permit: tokio::sync::SemaphorePermit<'a>,
}

impl<'a> DownloadSlot<'a> {
    pub fn controlled(mut self, control: &'a DownloadControl) -> Self {
        self.control = Some(control);
        self
    }

    pub async fn stage_stream_in<S>(
        self,
        directory: &Path,
        expected: Option<u64>,
        stream: S,
        mut progress: impl FnMut(u64, u64),
    ) -> Result<plain_libs::temporary::NamedTempFile, String>
    where
        S: Stream<Item = Result<bytes::Bytes, String>> + Send,
    {
        let total = expected.unwrap_or_default();
        progress(0, total);
        if let Some(control) = self.control {
            control.wait_running().await?;
        }
        let mut last = std::time::Instant::now();
        let mut received = 0;
        let file = write_download(directory, expected, stream, self.control, |bytes| {
            received = bytes;
            if Some(bytes) == expected || last.elapsed() >= Duration::from_millis(150) {
                progress(bytes, total);
                last = std::time::Instant::now();
            }
        })
        .await?;
        if expected.is_none() {
            progress(received, received);
        }
        Ok(file)
    }
}

pub struct RemoteCache {
    cache: PathBuf,
    client: OnceLock<Result<http_client::Client, String>>,
    verified_client: OnceLock<Result<http_client::Client, String>>,
    locks: plain_libs::utils::keyed_locks::KeyedLocks,
    permits: Semaphore,
}
impl RemoteCache {
    pub fn new(cache: PathBuf) -> Self {
        Self {
            cache,
            client: OnceLock::new(),
            verified_client: OnceLock::new(),
            locks: plain_libs::utils::keyed_locks::KeyedLocks::new(),
            permits: Semaphore::new(DOWNLOAD_CONCURRENCY),
        }
    }
    fn directory(&self) -> PathBuf {
        self.cache.join("remote_files")
    }
    pub async fn download(
        &self,
        raw: &str,
        name: &str,
        cache_key: Option<&str>,
        mut stop: watch::Receiver<bool>,
        client: Option<&http_client::Client>,
    ) -> Result<String, String> {
        if *stop.borrow() {
            return Err("Download canceled".into());
        }
        let work = async {
            let url = url(raw)?;
            let directory = self.directory();
            self.download_with(&directory, raw, name, cache_key, || async move {
                let client = match client {
                    Some(client) => client,
                    None => self
                        .client
                        .get_or_init(|| {
                            http_client::builder()
                                .danger_accept_invalid_certs(true)
                                .connect_timeout(Duration::from_secs(10))
                                .build()
                                .map_err(|error| error.to_string())
                        })
                        .as_ref()
                        .map_err(Clone::clone)?,
                };
                let response =
                    tokio::time::timeout(Duration::from_secs(30), client.get(url).send())
                        .await
                        .map_err(|_| "Download response timed out".to_owned())?
                        .map_err(|error| error.to_string())?;
                if !response.status().is_success() {
                    return Err(format!("Download HTTP {}", response.status().as_u16()));
                }
                let length = response.content_length();
                Ok((
                    length,
                    response
                        .bytes_stream()
                        .map(|chunk| chunk.map_err(|error| error.to_string())),
                ))
            })
            .await
        };
        tokio::select! {
            biased;
            _ = stop.changed() => Err("Download canceled".into()),
            result = work => result,
        }
    }
    pub async fn stage(
        &self,
        raw: &str,
        mut stop: watch::Receiver<bool>,
    ) -> Result<plain_libs::temporary::NamedTempFile, String> {
        if *stop.borrow() {
            return Err("Download canceled".into());
        }
        let url = url(raw)?;
        let work = async {
            let _permit = self.reserve().await?;
            let client = self
                .verified_client
                .get_or_init(|| {
                    http_client::builder()
                        .connect_timeout(Duration::from_secs(10))
                        .read_timeout(Duration::from_secs(10))
                        .redirect(http_client::redirect::Policy::limited(20))
                        .build()
                        .map_err(|error| error.to_string())
                })
                .as_ref()
                .map_err(Clone::clone)?;
            let response = client
                .get(url)
                .send()
                .await
                .map_err(|error| error.to_string())?;
            if !response.status().is_success() {
                return Err(format!("Download HTTP {}", response.status().as_u16()));
            }
            let expected = response.content_length();
            write_download(
                &self.directory(),
                expected,
                response
                    .bytes_stream()
                    .map(|chunk| chunk.map_err(|error| error.to_string())),
                None,
                |_| {},
            )
            .await
        };
        tokio::select! {
            biased;
            _ = stop.changed() => Err("Download canceled".into()),
            result = work => result,
        }
    }
    pub async fn reserve(&self) -> Result<DownloadSlot<'_>, String> {
        let permit = self
            .permits
            .acquire()
            .await
            .map_err(|error| error.to_string())?;
        Ok(DownloadSlot {
            _permit: permit,
            control: None,
        })
    }

    async fn download_with<F, FF, S>(
        &self,
        directory: &Path,
        raw: &str,
        name: &str,
        cache_key: Option<&str>,
        fetch: F,
    ) -> Result<String, String>
    where
        F: FnOnce() -> FF,
        FF: std::future::Future<Output = Result<(Option<u64>, S), String>>,
        S: Stream<Item = Result<bytes::Bytes, String>> + Send,
    {
        let destination = destination(directory, raw, name, cache_key)?;
        let key = destination.to_string_lossy().into_owned();
        self.locks
            .with_lock(key, async {
                if cache_key.is_some()
                    && tokio::fs::metadata(&destination)
                        .await
                        .is_ok_and(|metadata| metadata.is_file())
                {
                    return Ok(destination.to_string_lossy().into_owned());
                }
                let _permit = self.reserve().await?;
                let (expected, stream) = fetch().await?;
                let temporary = write_download(directory, expected, stream, None, |_| {}).await?;
                temporary
                    .persist_noclobber(&destination)
                    .map_err(|error| error.to_string())?;
                Ok(destination.to_string_lossy().into_owned())
            })
            .await
    }
}
async fn write_download<S>(
    directory: &Path,
    expected: Option<u64>,
    stream: S,
    control: Option<&DownloadControl>,
    mut progress: impl FnMut(u64),
) -> Result<plain_libs::temporary::NamedTempFile, String>
where
    S: Stream<Item = Result<bytes::Bytes, String>> + Send,
{
    let parent = directory.to_path_buf();
    let temporary = tokio::task::spawn_blocking(move || {
        std::fs::create_dir_all(&parent)?;
        plain_libs::temporary::Builder::new()
            .prefix("remote-")
            .tempfile_in(parent)
    })
    .await
    .map_err(|error| error.to_string())?
    .map_err(|error| error.to_string())?;
    let mut output =
        tokio::fs::File::from_std(temporary.reopen().map_err(|error| error.to_string())?);
    let mut size = 0u64;
    tokio::pin!(stream);
    loop {
        if let Some(control) = control {
            control.wait_running().await?;
        }
        let chunk = tokio::time::timeout(Duration::from_secs(60), stream.next())
            .await
            .map_err(|_| "Download body timed out")?;
        if let Some(control) = control {
            control.wait_running().await?;
        }
        let Some(chunk) = chunk else { break };
        let chunk = chunk?;
        size = size
            .checked_add(chunk.len() as u64)
            .ok_or("Download too large")?;
        if expected.is_some_and(|expected| size > expected) {
            return Err("Download exceeds declared length".into());
        }
        output
            .write_all(&chunk)
            .await
            .map_err(|error| error.to_string())?;
        progress(size);
    }
    if expected.is_some_and(|expected| size != expected) {
        return Err("Download ended before declared length".into());
    }
    output.flush().await.map_err(|error| error.to_string())?;
    drop(output.into_std().await);
    Ok(temporary)
}

fn url(raw: &str) -> Result<http_client::Url, String> {
    let url = http_client::Url::parse(raw).map_err(|error| error.to_string())?;
    if !matches!(url.scheme(), "http" | "https") || url.host_str().is_none() {
        return Err("HTTP download URL required".into());
    }
    Ok(url)
}
fn destination(
    directory: &Path,
    raw: &str,
    name: &str,
    cache_key: Option<&str>,
) -> Result<PathBuf, String> {
    let url = url(raw)?;
    let name = if name.is_empty() {
        url.path().rsplit('/').next().unwrap_or_default()
    } else {
        name
    };
    let extension = name
        .rsplit_once('.')
        .map(|(_, extension)| extension)
        .filter(|extension| {
            !extension.is_empty()
                && extension.len() <= 16
                && extension.bytes().all(|byte| byte.is_ascii_alphanumeric())
        });
    let key = if let Some(cache_key) = cache_key {
        let mut hash = Sha256::new();
        let origin = url.origin().ascii_serialization();
        for part in ["remote-file-v1", origin.as_str(), name, cache_key] {
            hash.update((part.len() as u64).to_be_bytes());
            hash.update(part.as_bytes());
        }
        plain_libs::utils::hex::bytes_to_hex(&hash.finalize())
    } else {
        plain_libs::utils::uuid::Uuid::new_v4().into_string()
    };
    Ok(directory.join(match extension {
        Some(extension) => format!("{key}.{extension}"),
        None => key,
    }))
}

#[cfg(test)]
#[path = "../../../../../tests/plain-rs/unit/features/services/files/remote_cache.rs"]
mod tests;
