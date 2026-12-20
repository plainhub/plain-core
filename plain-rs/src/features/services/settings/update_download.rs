use crate::features::capability::Capability;
use crate::features::prefs::pref_keys::SKIP_VERSION;
use crate::features::prefs::security::UpdateInfo;
use crate::features::services::settings::updates;
use crate::infrastructure::types::Long;
use crate::runtime::Runtime as CoreRuntime;
use futures_util::StreamExt;
use plain_libs::anyhow::{Result, anyhow, ensure};
use plain_libs::crypto::release::RELEASE_SIGNING_PUBLIC_KEY;
use plain_libs::protocols::http_client;
use serde::{Deserialize, Serialize};
use std::{
    path::{Path, PathBuf},
    sync::{
        Mutex, OnceLock,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};
use tokio::{io::AsyncWriteExt, sync::watch};

mod proof;
use proof::{Asset, Proof, VerifiedRelease};

#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, plain_graphql::Enum,
)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum AppUpdateDownloadStatus {
    #[default]
    Idle,
    Downloading,
    Completed,
    Failed,
    Canceled,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, plain_graphql::SimpleObject)]
#[serde(rename_all = "camelCase")]
pub struct AppUpdateDownload {
    pub core_id: plain_graphql::ID,
    pub task_id: plain_graphql::ID,
    pub revision: Long,
    pub status: AppUpdateDownloadStatus,
    pub progress: i32,
    pub file_path: String,
    pub error: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct Identity {
    version: String,
    url: String,
    size: u64,
}
impl From<&UpdateInfo> for Identity {
    fn from(info: &UpdateInfo) -> Self {
        Self {
            version: info.new_version.clone(),
            url: info.download_url.clone(),
            size: info.size,
        }
    }
}
pub(super) fn validate_offer(info: &UpdateInfo) -> Result<()> {
    if !info.download_url.is_empty() {
        Asset::for_update(&Identity::from(info))?;
    }
    Ok(())
}

struct Task {
    cancel: watch::Sender<bool>,
    join: tokio::task::JoinHandle<()>,
}
struct State {
    snapshot: AppUpdateDownload,
    cancel: Option<watch::Sender<bool>>,
    recovery_pending: bool,
}
impl Default for State {
    fn default() -> Self {
        Self {
            snapshot: AppUpdateDownload {
                core_id: plain_libs::utils::uuid::Uuid::new_v4().into_string().into(),
                ..Default::default()
            },
            cancel: None,
            recovery_pending: false,
        }
    }
}
#[derive(Default)]
pub struct Runtime {
    command: tokio::sync::Mutex<Option<Task>>,
    state: Mutex<State>,
    closed: AtomicBool,
    #[cfg(any(test, feature = "test-seams"))]
    test_public_key: OnceLock<String>,
}
impl Runtime {
    fn public_key(&self) -> &str {
        #[cfg(any(test, feature = "test-seams"))]
        if let Some(key) = self.test_public_key.get() {
            return key;
        }
        RELEASE_SIGNING_PUBLIC_KEY.trim()
    }

    pub fn schedule_reconcile(state: &CoreRuntime) {
        let state = state.clone();
        tokio::spawn(async move {
            if let Err(error) = reconcile(&state).await {
                if !*state.stop.borrow() {
                    log::debug!("Update download recovery failed: {error}");
                }
            }
        });
    }
    pub fn notify_snapshot(
        &self,
        host: &crate::infrastructure::host::bridge::Host,
    ) -> Result<(), String> {
        let current = self.state.lock().unwrap();
        let snapshot = plain_libs::serde_json::to_value(&current.snapshot)
            .map_err(|error| error.to_string())?;
        host.notify("appUpdateDownloadChanged", snapshot)
    }
    fn publish(&self, state: &CoreRuntime, mut snapshot: AppUpdateDownload) -> AppUpdateDownload {
        let mut current = self.state.lock().unwrap();
        snapshot.core_id = current.snapshot.core_id.clone();
        snapshot.revision = Long(current.snapshot.revision.0 + 1);
        current.snapshot = snapshot.clone();
        if let Err(error) = state.host.notify(
            "appUpdateDownloadChanged",
            plain_libs::serde_json::to_value(&snapshot).unwrap(),
        ) {
            log::warn!("Update download callback: {error}");
            if !current.recovery_pending && state.host.connected() {
                current.recovery_pending = true;
                let state = state.clone();
                tokio::spawn(async move {
                    let permit = state.host.reserve_callback().await;
                    let mut current = state.update_checks.download.state.lock().unwrap();
                    if let Ok(permit) = permit {
                        if let Err(error) = state.host.notify_reserved_callback(
                            "appUpdateDownloadChanged",
                            plain_libs::serde_json::to_value(&current.snapshot).unwrap(),
                            permit,
                        ) {
                            log::warn!("Update download recovery callback: {error}");
                        }
                    }
                    current.recovery_pending = false;
                });
            }
        }
        snapshot
    }
    fn expose_verified(&self, state: &CoreRuntime, path: String) -> AppUpdateDownload {
        let snapshot = self.state.lock().unwrap().snapshot.clone();
        if snapshot.status == AppUpdateDownloadStatus::Completed && snapshot.file_path == path {
            return snapshot;
        }
        self.publish(
            state,
            AppUpdateDownload {
                status: AppUpdateDownloadStatus::Completed,
                progress: 100,
                file_path: path,
                ..Default::default()
            },
        )
    }

    pub(super) fn invalidate(&self) {
        if let Some(cancel) = &self.state.lock().unwrap().cancel {
            cancel.send_replace(true);
        }
    }
    pub async fn lock_for_cache_clear(&self) -> impl Send + '_ {
        let mut task = self.command.lock().await;
        stop(&mut task).await;
        task
    }
    pub fn reset_after_cache_clear(&self, state: &CoreRuntime) -> Result<()> {
        updates::update(
            state,
            plain_libs::serde_json::json!({"downloadedApkPath":""}),
        )?;
        self.state.lock().unwrap().cancel = None;
        self.publish(state, AppUpdateDownload::default());
        Ok(())
    }
    pub async fn shutdown(&self) {
        self.closed.store(true, Ordering::Release);
        let mut task = self.command.lock().await;
        stop(&mut task).await;
    }
}
async fn stop(task: &mut Option<Task>) {
    if let Some(task) = task.take() {
        task.cancel.send_replace(true);
        if let Err(error) = task.join.await {
            log::error!("Update download task: {error}");
        }
    }
}

#[derive(Clone, Copy)]
pub enum Command {
    Reconcile,
    Start,
    Cancel,
}

pub async fn reconcile(state: &CoreRuntime) -> Result<()> {
    ensure!(!*state.stop.borrow(), "Rust core stopped");
    let capabilities = crate::features::services::capabilities::snapshot(&state.host).await?;
    if capabilities.contains(&Capability::AppUpdates) {
        execute_owned(state.clone(), Command::Reconcile).await?;
    }
    Ok(())
}

pub async fn execute(state: &CoreRuntime, command: Command) -> Result<AppUpdateDownload> {
    crate::features::services::capabilities::require(&state.host, Capability::AppUpdates).await?;
    let state = state.clone();
    tokio::spawn(async move { execute_owned(state, command).await }).await?
}
async fn execute_owned(state: CoreRuntime, command: Command) -> Result<AppUpdateDownload> {
    let runtime = state.update_checks.download.clone();
    let mut task = runtime.command.lock().await;
    ensure!(
        !runtime.closed.load(Ordering::Acquire) && !*state.stop.borrow(),
        "Rust core stopped"
    );
    if !matches!(command, Command::Reconcile) {
        stop(&mut task).await;
    }
    let _settings = state.update_checks.cache.lock().await;
    ensure!(!runtime.closed.load(Ordering::Acquire), "Rust core stopped");
    let info = updates::info(&state)?;
    match command {
        Command::Start => {
            let version = &state.host.startup().app_version;
            ensure!(
                crate::features::updates::available(
                    &info,
                    version,
                    &state.prefs.get_or(SKIP_VERSION, String::new())
                ),
                "No application update available"
            );
            let identity = Identity::from(&info);
            Asset::for_update(&identity)?;
            if !info.downloaded_apk_path.is_empty() {
                if let Some(path) = recheck(&state, &info).await? {
                    return Ok(runtime.expose_verified(&state, path));
                }
                forget_download(&state, &info.downloaded_apk_path)?;
                runtime.publish(&state, AppUpdateDownload::default());
                return Err(anyhow!(
                    "Cached update no longer verifies; download it again"
                ));
            }
            let id = plain_libs::utils::uuid::Uuid::new_v4().into_string();
            let (cancel, receiver) = watch::channel(false);
            runtime.state.lock().unwrap().cancel = Some(cancel.clone());
            let snapshot = runtime.publish(
                &state,
                AppUpdateDownload {
                    task_id: id.clone().into(),
                    status: AppUpdateDownloadStatus::Downloading,
                    ..Default::default()
                },
            );
            let worker_state = state.clone();
            let join = tokio::spawn(async move { run(worker_state, id, identity, receiver).await });
            *task = Some(Task { cancel, join });
            Ok(snapshot)
        }
        Command::Cancel => {
            discard(&state, &info.downloaded_apk_path)?;
            updates::update(
                &state,
                plain_libs::serde_json::json!({"downloadedApkPath":""}),
            )?;
            runtime.state.lock().unwrap().cancel = None;
            Ok(runtime.publish(&state, AppUpdateDownload::default()))
        }
        Command::Reconcile => {
            let snapshot = runtime.state.lock().unwrap().snapshot.clone();
            if snapshot.status == AppUpdateDownloadStatus::Downloading {
                return Ok(snapshot);
            }
            let restored = match recheck(&state, &info).await {
                Ok(restored) => restored,
                Err(error) => {
                    if !*state.stop.borrow() {
                        runtime.publish(
                            &state,
                            AppUpdateDownload {
                                status: AppUpdateDownloadStatus::Failed,
                                error: error.to_string(),
                                ..Default::default()
                            },
                        );
                    }
                    return Err(error);
                }
            };
            if let Some(path) = restored {
                return Ok(runtime.expose_verified(&state, path));
            }
            if !info.downloaded_apk_path.is_empty() {
                forget_download(&state, &info.downloaded_apk_path)?;
            }
            if snapshot.status == AppUpdateDownloadStatus::Completed {
                return Ok(runtime.publish(&state, AppUpdateDownload::default()));
            }
            Ok(snapshot)
        }
    }
}
fn validate_url(raw: &str) -> Result<http_client::Url> {
    let url = http_client::Url::parse(raw)?;
    ensure!(
        url.scheme() == "https"
            && url.host_str().is_some()
            && url.username().is_empty()
            && url.password().is_none(),
        "Invalid update download URL"
    );
    Ok(url)
}
fn client() -> Result<&'static http_client::Client> {
    static CLIENT: OnceLock<Result<http_client::Client, String>> = OnceLock::new();
    CLIENT
        .get_or_init(|| {
            http_client::builder()
                .https_only(true)
                .user_agent("PlainHub")
                .connect_timeout(Duration::from_secs(30))
                .timeout(Duration::from_secs(1800))
                .build()
                .map_err(|error| error.to_string())
        })
        .as_ref()
        .map_err(|error| anyhow!(error.clone()))
}
async fn canceled(cancel: &mut watch::Receiver<bool>, stop: &mut watch::Receiver<bool>) {
    if *cancel.borrow() || *stop.borrow() {
        return;
    }
    tokio::select! { _=cancel.changed()=>{}, _=stop.changed()=>{} }
}
async fn run(
    state: CoreRuntime,
    id: String,
    identity: Identity,
    mut cancel: watch::Receiver<bool>,
) {
    let result = transfer(&state, &id, &identity, &mut cancel).await;
    let runtime = &state.update_checks.download;
    let snapshot = match result {
        Ok(path) => AppUpdateDownload {
            task_id: id.into(),
            status: AppUpdateDownloadStatus::Completed,
            progress: 100,
            file_path: path,
            ..Default::default()
        },
        Err(error) => AppUpdateDownload {
            task_id: id.into(),
            status: if *cancel.borrow() || *state.stop.borrow() {
                AppUpdateDownloadStatus::Canceled
            } else {
                AppUpdateDownloadStatus::Failed
            },
            error: error.to_string(),
            ..Default::default()
        },
    };
    runtime.publish(&state, snapshot);
}
async fn transfer(
    state: &CoreRuntime,
    id: &str,
    identity: &Identity,
    cancel: &mut watch::Receiver<bool>,
) -> Result<String> {
    let mut stop = state.stop.clone();
    let asset = Asset::for_update(identity)?;
    let client = client()?;
    let proof = tokio::select! {
        biased;
        _=canceled(cancel, &mut stop)=>return Err(anyhow!("Update download canceled")),
        proof=asset.download_proof(client)=>proof?,
    };
    let release = proof.verify(identity, state.update_checks.download.public_key())?;
    let response = tokio::select! {
        biased;
        _=canceled(cancel, &mut stop)=>return Err(anyhow!("Update download canceled")),
        response=client.get(asset.url).send()=>response?,
    }
    .error_for_status()?;
    let total = response.content_length();
    let stream = response
        .bytes_stream()
        .map(|chunk| chunk.map_err(plain_libs::anyhow::Error::from));
    save_stream(state, id, identity, release, stream, total, cancel).await
}
async fn save_stream<B: AsRef<[u8]>>(
    state: &CoreRuntime,
    id: &str,
    identity: &Identity,
    release: VerifiedRelease,
    stream: impl futures_util::Stream<Item = Result<B>>,
    total: Option<u64>,
    cancel: &mut watch::Receiver<bool>,
) -> Result<String> {
    if let Some(total) = total {
        ensure!(
            identity.size == 0 || total == identity.size,
            "Update download size mismatch"
        );
    }
    let root = state.cache.app_updates();
    std::fs::create_dir_all(&root)?;
    ensure!(
        std::fs::symlink_metadata(&root)?.file_type().is_dir(),
        "Invalid update cache directory"
    );
    let staging = plain_libs::temporary::Builder::new()
        .prefix(".download-")
        .tempdir_in(&root)?;
    let mut stop = state.stop.clone();
    futures_util::pin_mut!(stream);
    let mut output = tokio::fs::File::create(staging.path().join("package")).await?;
    let mut downloaded = 0u64;
    let mut last_progress = 0;
    let result: Result<()> = async {
        loop {
            let chunk = tokio::select! {
                biased;
                _=canceled(cancel, &mut stop)=>return Err(anyhow!("Update download canceled")),
                chunk=stream.next()=>chunk,
            };
            let Some(chunk) = chunk else {
                break;
            };
            let chunk = chunk?;
            let chunk = chunk.as_ref();
            downloaded = downloaded
                .checked_add(chunk.len() as u64)
                .ok_or_else(|| anyhow!("Update download too large"))?;
            ensure!(
                identity.size == 0 || downloaded <= identity.size,
                "Update download size mismatch"
            );
            output.write_all(chunk).await?;
            let progress = percentage(
                downloaded,
                total.or((identity.size > 0).then_some(identity.size)),
            );
            if progress != last_progress {
                state.update_checks.download.publish(
                    state,
                    AppUpdateDownload {
                        task_id: id.into(),
                        status: AppUpdateDownloadStatus::Downloading,
                        progress,
                        ..Default::default()
                    },
                );
                last_progress = progress;
            }
        }
        ensure!(
            downloaded > 0
                && (identity.size == 0 || downloaded == identity.size)
                && total.is_none_or(|total| total == downloaded),
            "Incomplete update download"
        );
        output.flush().await?;
        Ok(())
    }
    .await;
    drop(output);
    result?;
    let staged_dir = staging.path().to_owned();
    tokio::task::spawn_blocking(move || {
        release.verify_package(&staged_dir.join("package"))?;
        release.write_proof(&staged_dir)
    })
    .await??;
    let _settings = tokio::select! {
        biased;
        _=canceled(cancel, &mut stop)=>return Err(anyhow!("Update download canceled")),
        settings=state.update_checks.cache.lock()=>settings,
    };
    ensure!(
        !*cancel.borrow() && !*stop.borrow(),
        "Update download canceled"
    );
    tokio::select! {
        biased;
        _=canceled(cancel, &mut stop)=>return Err(anyhow!("Update download canceled")),
        result=crate::features::services::capabilities::require(&state.host, Capability::AppUpdates)=>result?,
    }
    ensure!(
        !*cancel.borrow() && !*stop.borrow(),
        "Update download canceled"
    );
    let current = updates::info(&state)?;
    let version = &state.host.startup().app_version;
    ensure!(
        Identity::from(&current) == *identity
            && crate::features::updates::available(
                &current,
                version,
                &state.prefs.get_or(SKIP_VERSION, String::new())
            ),
        "Update source changed during download"
    );
    std::fs::write(
        staging.path().join("source.json"),
        plain_libs::serde_json::to_vec(identity)?,
    )?;
    let target = root.join(id);
    std::fs::rename(staging.path(), &target)?;
    let path = target.join("package").to_string_lossy().into_owned();
    if let Err(error) = updates::update(
        state,
        plain_libs::serde_json::json!({"downloadedApkPath":path}),
    ) {
        std::fs::remove_dir_all(&target)?;
        return Err(error);
    }
    Ok(path)
}
fn percentage(downloaded: u64, total: Option<u64>) -> i32 {
    total
        .filter(|total| *total > 0)
        .map(|total| ((downloaded as u128 * 100 / total as u128).min(99)) as i32)
        .unwrap_or(0)
}
async fn recheck(state: &CoreRuntime, info: &UpdateInfo) -> Result<Option<String>> {
    let state = state.clone();
    let info = info.clone();
    tokio::task::spawn_blocking(move || restored(&state, &info)).await?
}

fn restored(state: &CoreRuntime, info: &UpdateInfo) -> Result<Option<String>> {
    let version = &state.host.startup().app_version;
    if info.downloaded_apk_path.is_empty()
        || !crate::features::updates::available(
            info,
            version,
            &state.prefs.get_or(SKIP_VERSION, String::new()),
        )
    {
        return Ok(None);
    }
    let path = Path::new(&info.downloaded_apk_path);
    let Some(parent) = owned_directory(state, path) else {
        return Ok(None);
    };
    if !std::fs::symlink_metadata(path).is_ok_and(|metadata| metadata.file_type().is_file()) {
        return Ok(None);
    }
    let metadata = parent.join("source.json");
    if !std::fs::symlink_metadata(&metadata)
        .is_ok_and(|metadata| metadata.file_type().is_file() && metadata.len() <= 4096)
    {
        return Ok(None);
    }
    let Ok(saved) = plain_libs::serde_json::from_slice::<Identity>(&std::fs::read(metadata)?)
    else {
        return Ok(None);
    };
    let length = std::fs::metadata(path)?.len();
    if saved != Identity::from(info) || length == 0 || (saved.size > 0 && saved.size != length) {
        return Ok(None);
    }
    let verified = Proof::read(&parent)
        .and_then(|proof| proof.verify(&saved, state.update_checks.download.public_key()))
        .and_then(|release| release.verify_package(path));
    Ok(verified.is_ok().then(|| info.downloaded_apk_path.clone()))
}

fn owned_directory(state: &CoreRuntime, path: &Path) -> Option<PathBuf> {
    let parent = path.parent()?;
    let id = parent.file_name()?.to_str()?;
    if path.file_name()? != "package"
        || parent.parent()? != state.cache.app_updates()
        || id.is_empty()
        || id.len() > 64
        || !id
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
        || !std::fs::symlink_metadata(parent).is_ok_and(|metadata| metadata.file_type().is_dir())
    {
        return None;
    }
    Some(parent.to_owned())
}
fn forget_download(state: &CoreRuntime, path: &str) -> Result<()> {
    discard(state, path)?;
    updates::update(
        state,
        plain_libs::serde_json::json!({"downloadedApkPath":""}),
    )
}

fn discard(state: &CoreRuntime, path: &str) -> Result<()> {
    if let Some(directory) = owned_directory(state, Path::new(path)) {
        std::fs::remove_dir_all(directory)?;
    }
    Ok(())
}

#[cfg(test)]
#[path = "../../../../../tests/plain-rs/unit/features/services/settings/update_download.rs"]
mod tests;

#[cfg(any(test, feature = "test-seams"))]
pub mod test_fixture {
    use super::*;
    pub fn trust_release_key(state: &CoreRuntime) {
        let identity = Identity::from(&updates::info(state).unwrap());
        let (_, key) = proof::fixture(&identity, b"");
        let _ = state.update_checks.download.test_public_key.set(key);
    }

    pub async fn save(state: &CoreRuntime, id: &str, chunks: Vec<Vec<u8>>) -> Result<String> {
        let identity = Identity::from(&updates::info(state)?);
        trust_release_key(state);
        let bytes: Vec<u8> = chunks.iter().flatten().copied().collect();
        let (proof, key) = proof::fixture(&identity, &bytes);
        let release = proof.verify(&identity, &key)?;
        let total = chunks.iter().map(|chunk| chunk.len() as u64).sum();
        let (_cancel, mut receiver) = watch::channel(false);
        let stream =
            futures_util::stream::iter(chunks.into_iter().map(Ok::<_, plain_libs::anyhow::Error>));
        save_stream(
            state,
            id,
            &identity,
            release,
            stream,
            Some(total),
            &mut receiver,
        )
        .await
    }
}
