use crate::server::ServerState;
use plain_rs::features::files::tasks::{FileTask, FileTaskType};

use super::{resource::PeerResource, upload};
use futures_util::StreamExt;
use plain_libs::{
    anyhow::{Error, Result, anyhow, ensure},
    axum::{body::Bytes, http::StatusCode},
    filesystem::deletion::Plan,
    serde_json::{self, json},
};
use plain_rs::features::services::{
    files::{file_task_media, upload_chunks::MAX_UPLOAD_WRITE_BYTES},
    peers::managed_resources::PeerRoute,
};
use std::{path::Path, sync::Arc};
use tokio::{fs, io::AsyncReadExt, sync::mpsc};

pub(crate) fn enqueue(
    state: ServerState,
    client: &str,
    kind: FileTaskType,
    sources: Vec<String>,
    dst_dir: String,
    overwrite: bool,
    peer: String,
) -> Result<FileTask> {
    ensure!(
        !sources.is_empty() && !dst_dir.is_empty() && !peer.is_empty(),
        "Missing transfer destination or sources"
    );
    let files = state.files.clone();
    files.enqueue(client, kind, sources.clone(), async move {
        let mut done = Vec::new();
        let result = async {
            let route = state.managed_resources.route(&state, &peer).await?;
            let moving = kind == FileTaskType::Move;
            state
                .file_platform
                .authorize_paths(&sources, moving)
                .await?;
            for source in sources {
                ensure!(!plain_rs::features::files::tasks::deleting(), "File task deleted");
                state.file_platform.protect_tree(&source, moving).await?;
                transfer(&state, &route, &source, &dst_dir, moving, overwrite).await?;
                done.push(source);
            }
            Ok(())
        }
        .await;
        (done, result)
    })
}

fn remote_path(dst_dir: &str, relative: &Path) -> Result<String> {
    let mut path = dst_dir.trim_end_matches('/').to_owned();
    for component in relative.components() {
        let std::path::Component::Normal(name) = component else {
            return Err(anyhow!("Invalid relative path"));
        };
        let name = name.to_str().ok_or_else(|| anyhow!("Invalid filename"))?;
        ensure!(
            !name.contains(['\\', '\r', '\n', '"']),
            "Unsupported transfer filename"
        );
        path.push('/');
        path.push_str(name);
    }
    Ok(path)
}

async fn transfer(
    state: &ServerState,
    route: &Arc<PeerRoute>,
    source: &str,
    dst_dir: &str,
    moving: bool,
    overwrite: bool,
) -> Result<()> {
    let root = file_task_media::normalized(Path::new(source)).await?;
    let path = Path::new(&root);
    let parent = path
        .parent()
        .ok_or_else(|| anyhow!("Missing source parent"))?;
    let checked = path.to_owned();
    let plan = tokio::task::spawn_blocking(move || Plan::inspect(&checked)).await??;
    let directories = plan.transfer_directories()?;
    for directory in directories {
        ensure!(!plain_rs::features::files::tasks::deleting(), "File task deleted");
        let target = remote_path(dst_dir, directory.strip_prefix(parent)?)?;
        let request = json!({"query":"mutation($path:String!){createDir(path:$path){path}}","variables":{"path":target}});
        let data = route.exchange(state, &request.to_string(), None).await?;
        let response: serde_json::Value = serde_json::from_slice(&data)?;
        ensure!(
            response["data"]["createDir"]["path"].is_string(),
            "Failed to create destination directory: {}",
            response["errors"]
        );
    }
    let mut targets = Vec::new();
    for file in &plan.files {
        ensure!(!plain_rs::features::files::tasks::deleting(), "File task deleted");
        state.file_platform.authorize(file, false).await?;
        let target = remote_path(dst_dir, Path::new(file).strip_prefix(parent)?)?;
        let (dir, name) = target
            .rsplit_once('/')
            .ok_or_else(|| anyhow!("Invalid destination path"))?;
        let dir = if dir.is_empty() { "/" } else { dir };
        let saved = send_file(state, route, file, dir, name, overwrite).await?;
        if moving {
            targets.push(remote_path(dir, Path::new(&saved))?);
        }
    }
    if moving {
        let items = file_task_media::identities(&state.file_platform, &plan.files).await?;
        for (file, target) in plan.files.iter().zip(targets) {
            ensure!(!plain_rs::features::files::tasks::deleting(), "File task deleted");
            verify(state, route, file, &target).await?;
        }
        state.file_platform.authorize(&root, true).await?;
        route.check_current(state)?;
        ensure!(!plain_rs::features::files::tasks::deleting(), "File task deleted");
        let outcome = tokio::task::spawn_blocking(move || plan.execute()).await?;
        state
            .files
            .finish_deletion(source, &root, items, &outcome)
            .await?;
        ensure!(
            outcome.removed && outcome.failures.is_empty(),
            "Source removal incomplete"
        );
    }
    Ok(())
}

async fn send_file(
    state: &ServerState,
    route: &Arc<PeerRoute>,
    source: &str,
    dir: &str,
    name: &str,
    overwrite: bool,
) -> Result<String> {
    let mut file = fs::File::open(source).await?;
    let size = file.metadata().await?.len();
    let metadata = json!({"dir":dir,"replace":overwrite,"size":size}).to_string();
    let (tx, rx) = mpsc::channel(2);
    let request = upload::request(
        state.clone(),
        route.clone(),
        "upload",
        &metadata,
        name,
        "application/octet-stream",
        rx,
    )?;
    let send = async move {
        let mut sent = 0;
        loop {
            ensure!(!plain_rs::features::files::tasks::deleting(), "File task deleted");
            let mut buffer = vec![0; MAX_UPLOAD_WRITE_BYTES];
            let n = file.read(&mut buffer).await?;
            if n == 0 {
                break;
            }
            sent += n as u64;
            ensure!(sent <= size, "Source file grew during transfer");
            buffer.truncate(n);
            tx.send(Ok(Bytes::from(buffer)))
                .await
                .map_err(|_| anyhow!("Upload stopped"))?;
        }
        ensure!(sent == size, "Source file changed during transfer");
        Ok::<_, Error>(())
    };
    let ((status, body), _) = tokio::try_join!(request, send)?;
    ensure!(status == StatusCode::CREATED, "Upload failed: {status}");
    let saved = String::from_utf8(body)?;
    ensure!(
        !saved.is_empty() && !saved.contains(['/', '\\']) && !matches!(saved.as_str(), "." | ".."),
        "Invalid upload receipt"
    );
    Ok(saved)
}

async fn verify(state: &ServerState, route: &PeerRoute, file: &str, target: &str) -> Result<()> {
    let remote = PeerResource::open(state.clone(), &route.peer.id, target, None)
        .await
        .map_err(Error::msg)?;
    let mut local = fs::File::open(file).await?;
    ensure!(
        remote.size == local.metadata().await?.len(),
        "Transferred size mismatch"
    );
    if remote.size > 0 {
        let mut stream = remote.download().await.map_err(Error::msg)?.bytes_stream();
        let mut buffer = Vec::new();
        while let Some(chunk) = stream.next().await {
            ensure!(!plain_rs::features::files::tasks::deleting(), "File task deleted");
            let bytes = chunk?;
            buffer.resize(bytes.len(), 0);
            local.read_exact(&mut buffer).await?;
            ensure!(buffer[..] == bytes[..], "Transferred content mismatch");
        }
    }
    ensure!(local.read(&mut [0]).await? == 0, "Incomplete transfer");
    remote.check_current().map_err(Error::msg)
}

#[cfg(all(test, feature = "http_transport"))]
#[path = "../../../tests/plain-server/unit/managed_peers/transfer.rs"]
mod tests;
