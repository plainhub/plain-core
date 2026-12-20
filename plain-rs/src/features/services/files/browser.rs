use plain_libs::media::isobmff::{self, PreviewRewrite};
use sha2::{Digest, Sha256};
use std::{
    path::{Path, PathBuf},
    sync::Arc,
    time::SystemTime,
};

#[derive(Clone, Copy, Eq, PartialEq)]
pub enum Operation {
    Remux,
    Transcode,
}
impl Operation {
    fn key(self) -> &'static str {
        match self {
            Self::Remux => "remux",
            Self::Transcode => "h264",
        }
    }
}
#[derive(Eq, PartialEq)]
struct Source {
    size: u64,
    modified: SystemTime,
    #[cfg(unix)]
    identity: (u64, u64, i64, i64),
}
impl Source {
    async fn read(path: &Path) -> Result<Self, String> {
        let metadata = tokio::fs::metadata(path)
            .await
            .map_err(|error| error.to_string())?;
        if !metadata.is_file() {
            return Err("Regular video file required".into());
        }
        Self::from_metadata(&metadata).map_err(|error| error.to_string())
    }
    fn from_metadata(metadata: &std::fs::Metadata) -> std::io::Result<Self> {
        #[cfg(unix)]
        use std::os::unix::fs::MetadataExt;
        Ok(Self {
            size: metadata.len(),
            modified: metadata.modified()?,
            #[cfg(unix)]
            identity: (metadata.dev(), metadata.ino(), metadata.ctime(), metadata.ctime_nsec()),
        })
    }
}
enum Conversion {
    Remux(PreviewRewrite),
    Transcode,
}
struct Output(PathBuf);
impl Drop for Output {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

pub struct Runtime {
    cache: PathBuf,
    conversion: tokio::sync::Mutex<()>,
    direct: std::sync::Mutex<plain_libs::LruCache<String, Source>>,
    #[cfg(test)]
    pub(super) png_attempts: std::sync::atomic::AtomicUsize,
    #[cfg(test)]
    inspections: std::sync::atomic::AtomicUsize,
}
impl Runtime {
    pub fn new(cache: PathBuf) -> Arc<Self> {
        Arc::new(Self {
            cache,
            conversion: tokio::sync::Mutex::new(()),
            direct: std::sync::Mutex::new(plain_libs::LruCache::new(64)),
            #[cfg(test)]
            png_attempts: Default::default(),
            #[cfg(test)]
            inspections: Default::default(),
        })
    }
    pub(super) fn streams_original(&self, path: &str, metadata: &std::fs::Metadata) -> bool {
        Source::from_metadata(metadata).is_ok_and(|current| {
            self.direct.lock().unwrap().get(path) == Some(&current)
        })
    }
    pub async fn convert(
        &self,
        path: &str,
        operation: Operation,
    ) -> Result<Option<PathBuf>, String> {
        self.convert_with(
            path,
            operation,
            || operation == Operation::Remux || transcode_available(),
            |input, output, conversion| async move {
                if let Conversion::Remux(rewrite) = conversion {
                    return media_task(move |canceled| {
                        let mut input = std::fs::File::open(input)?;
                        let mut writer = std::fs::OpenOptions::new().write(true).open(&output.0)?;
                        Ok(rewrite.apply(&mut input, &mut writer, canceled)?)
                    })
                    .await;
                }
                #[cfg(any(target_os = "macos", target_os = "ios", target_os = "windows"))]
                {
                    return media_task(move |canceled| {
                        crate::infrastructure::platform::video::transcode(
                            &input, &output.0, canceled,
                        )
                    })
                    .await;
                }
                #[cfg(target_os = "android")]
                {
                    return media_task(move |canceled| {
                        crate::infrastructure::platform::android::media::encode(
                            &input,
                            &output.0,
                            crate::infrastructure::platform::android::media::Operation::Transcode,
                            canceled,
                        )
                    })
                    .await;
                }
                #[cfg(not(any(
                    target_os = "android",
                    target_os = "macos",
                    target_os = "ios",
                    target_os = "windows"
                )))]
                {
                    media_task(move |canceled| {
                        Ok(isobmff::transcode_browser_video(
                            &input, &output.0, canceled,
                        )?)
                    })
                    .await
                }
            },
        )
        .await
    }
    async fn convert_with<S, E, EF>(
        &self,
        path: &str,
        operation: Operation,
        supported: S,
        encode: E,
    ) -> Result<Option<PathBuf>, String>
    where
        S: FnOnce() -> bool,
        E: FnOnce(PathBuf, Arc<Output>, Conversion) -> EF,
        EF: std::future::Future<Output = Result<bool, String>>,
    {
        let source = PathBuf::from(path);
        let before = Source::read(&source).await?;
        if before.size == 0 {
            return Ok(None);
        }
        let destination = cache_path(&self.cache, path, &before, operation);
        if operation == Operation::Remux && cached(&destination).await {
            return Ok(Some(destination));
        }
        let input = source.clone();
        let conversion = match operation {
            Operation::Remux => {
                #[cfg(test)]
                self.inspections.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                let inspection = tokio::task::spawn_blocking(move || isobmff::inspect(&input))
                    .await
                    .map_err(|error| error.to_string())?;
                match inspection {
                    Some((_, Some(rewrite))) => Conversion::Remux(rewrite),
                    Some((_, None)) => {
                        self.direct.lock().unwrap().insert(path.to_owned(), before);
                        return Ok(None);
                    }
                    None => return Ok(None),
                }
            }
            Operation::Transcode => {
                let eligible = tokio::task::spawn_blocking(move || {
                    let tracks = isobmff::tracks(&input)?;
                    (matches!(tracks.first_video_codec.as_deref(), Some("hvc1" | "hev1"))
                        && isobmff::mp4_milliseconds(&input).unwrap_or(0) <= 600_000)
                        .then_some(Conversion::Transcode)
                })
                .await
                .map_err(|error| error.to_string())?;
                let Some(conversion) = eligible else {
                    return Ok(None);
                };
                conversion
            }
        };
        if !supported() {
            return Ok(None);
        }
        let _conversion = self.conversion.lock().await;
        if Source::read(&source).await? != before {
            return Err("Source changed during video conversion".into());
        }
        if cached(&destination).await {
            return Ok(Some(destination));
        }
        let parent = destination.parent().ok_or("Missing video cache parent")?;
        tokio::fs::create_dir_all(parent)
            .await
            .map_err(|error| error.to_string())?;
        let temporary = Arc::new(Output(
            parent.join(format!("{}.mp4", plain_libs::utils::uuid::Uuid::new_v4())),
        ));
        let reservation = temporary.clone();
        tokio::task::spawn_blocking(move || {
            std::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&reservation.0)
                .map(drop)
        })
        .await
        .map_err(|error| error.to_string())?
        .map_err(|error| error.to_string())?;
        if !encode(source.clone(), temporary.clone(), conversion).await? {
            return Ok(None);
        }
        let metadata = tokio::fs::metadata(&temporary.0)
            .await
            .map_err(|error| error.to_string())?;
        if !metadata.is_file() || metadata.len() == 0 {
            return Err("Video encoder produced no output".into());
        }
        if Source::read(&source).await? != before {
            return Err("Source changed during video conversion".into());
        }
        tokio::fs::rename(&temporary.0, &destination)
            .await
            .map_err(|error| error.to_string())?;
        Ok(Some(destination))
    }
}
async fn cached(path: &Path) -> bool {
    tokio::fs::metadata(path)
        .await
        .is_ok_and(|metadata| metadata.is_file() && metadata.len() > 0)
}

fn cache_path(root: &Path, path: &str, source: &Source, operation: Operation) -> PathBuf {
    let mut hash = Sha256::new();
    hash.update(b"browser-video-v1\0");
    hash.update(operation.key());
    hash.update([0]);
    hash.update(path);
    hash.update(source.size.to_be_bytes());
    let (seconds, nanos) = plain_libs::utils::dbtime::unix_parts(source.modified);
    hash.update(seconds.to_be_bytes());
    hash.update(nanos.to_be_bytes());
    let key = plain_libs::utils::hex::bytes_to_hex(&hash.finalize());
    root.join("videos")
        .join(&key[..2])
        .join(format!("{key}.mp4"))
}
fn transcode_available() -> bool {
    #[cfg(target_os = "android")]
    let transcode = crate::infrastructure::platform::android::media::can_transcode();
    #[cfg(not(target_os = "android"))]
    let transcode = true;
    transcode
}

#[cfg(target_os = "android")]
pub async fn encode_android_file(
    input: crate::infrastructure::host::resource_stream::NativeResourceFile,
    output: PathBuf,
    operation: crate::infrastructure::platform::android::media::Operation,
    stop: tokio::sync::watch::Receiver<bool>,
) -> Result<bool, String> {
    let directory = output.parent().ok_or("Missing media output directory")?;
    let input =
        crate::features::services::files::input::prepare(input, directory, stop.clone()).await?;
    let encoding = media_task(move |cancel| {
        crate::infrastructure::platform::android::media::encode_file(
            input.file,
            input.offset,
            input.length,
            &output,
            operation,
            cancel,
        )
    });
    let mut stop = stop;
    tokio::select! {
        biased;
        _ = stop.changed() => Err("Video conversion canceled".into()),
        result = encoding => result,
    }
}

pub(super) async fn media_task<F>(encode: F) -> Result<bool, String>
where
    F: FnOnce(&std::sync::atomic::AtomicBool) -> plain_libs::anyhow::Result<bool> + Send + 'static,
{
    struct Cancellation(Arc<std::sync::atomic::AtomicBool>);
    impl Drop for Cancellation {
        fn drop(&mut self) {
            self.0.store(true, std::sync::atomic::Ordering::Release);
        }
    }
    let canceled = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let _cancellation = Cancellation(canceled.clone());
    tokio::task::spawn_blocking(move || encode(&canceled))
        .await
        .map_err(|error| error.to_string())?
        .map_err(|error| error.to_string())
}

#[cfg(test)]
#[path = "../../../../../tests/plain-rs/unit/features/services/files/browser.rs"]
mod tests;
