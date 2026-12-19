use super::{MAX_RESOURCE_READ_BYTES, NativeRequestScope, NativeResources};
use crate::managed_peers::resource::PeerResource;
use plain_rs::features::files::resource_link::{
    self, Resource, ResourcePurpose, ResourceType, Scope,
};
use plain_rs::features::services::files::{
    archive_downloads::{self, ZipFilesRequest},
    content::{self, Content, Options},
    file_tasks::named_directory,
    links,
    remote_cache::DownloadControl,
};
use std::path::PathBuf;
use tokio::io::AsyncReadExt;

pub enum ResourceDestination {
    Directory { directory: String, name: String },
    File(PathBuf),
}

#[derive(serde::Deserialize)]
pub struct DownloadFile {
    #[serde(flatten)]
    pub source: DownloadSource,
    pub name: String,
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum DownloadSource {
    Path(String),
    Media(String),
    Directory(String),
    Archive(ZipFilesRequest),
}

impl DownloadSource {
    pub(crate) fn link(
        &self,
        client: String,
        key: &[u8],
    ) -> Result<(&'static str, String), String> {
        let scope = Scope::Session(client);
        let seal = |resource| {
            resource_link::seal(&scope, key, &resource).map_err(|error| error.to_string())
        };
        Ok(match self {
            Self::Archive(selection) => {
                let payload =
                    plain_libs::serde_json::to_vec(selection).map_err(|error| error.to_string())?;
                (
                    "/zip/files",
                    resource_link::encrypt(&scope, ResourcePurpose::ZipFiles, key, &payload)
                        .map_err(|error| error.to_string())?,
                )
            }
            Self::Directory(path) => ("/zip/dir", seal(Resource::reference(path))?),
            Self::Path(path) => ("/fs", seal(Resource::reference(path))?),
            Self::Media(id) => (
                "/fs",
                seal(Resource {
                    r#type: ResourceType::Media,
                    id: id.clone(),
                    name: None,
                })?,
            ),
        })
    }
}

#[derive(serde::Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum DownloadEvent {
    Ready {
        id: u32,
    },
    Progress {
        index: usize,
        bytes: u64,
        total: u64,
    },
    Saved {
        index: usize,
        path: String,
    },
    Failed {
        index: usize,
        error: String,
    },
}

impl NativeResources {
    pub async fn export_batch(
        &self,
        scope: &NativeRequestScope,
        peer_id: Option<&str>,
        directory: &str,
        files: Vec<DownloadFile>,
        control: &DownloadControl,
        emit: impl Fn(DownloadEvent) + Sync,
    ) {
        use futures_util::StreamExt;
        use plain_rs::features::services::files::remote_cache::DOWNLOAD_CONCURRENCY;

        let emit = &emit;
        let concurrency = if files
            .iter()
            .any(|file| matches!(file.source, DownloadSource::Directory(_)))
        {
            1
        } else {
            DOWNLOAD_CONCURRENCY
        };
        let work = futures_util::stream::iter(files.into_iter().enumerate()).for_each_concurrent(
            concurrency,
            |(index, file)| async move {
                let destination = ResourceDestination::Directory {
                    directory: directory.into(),
                    name: file.name,
                };
                let result = self
                    .export_source(
                        scope,
                        peer_id,
                        &file.source,
                        destination,
                        control,
                        |bytes, total| {
                            emit(DownloadEvent::Progress {
                                index,
                                bytes,
                                total,
                            });
                        },
                    )
                    .await;
                emit(match result {
                    Ok(path) => DownloadEvent::Saved { index, path },
                    Err(error) => DownloadEvent::Failed { index, error },
                });
            },
        );
        tokio::select! {
            biased;
            _ = control.wait_canceled() => (),
            _ = work => (),
        }
    }

    pub async fn export(
        &self,
        scope: &NativeRequestScope,
        peer_id: Option<&str>,
        reference: &str,
        destination: ResourceDestination,
        progress: impl FnMut(u64, u64) + Send,
    ) -> Result<String, String> {
        self.export_source(
            scope,
            peer_id,
            &DownloadSource::Path(reference.into()),
            destination,
            &DownloadControl::default(),
            progress,
        )
        .await
    }

    async fn export_source(
        &self,
        scope: &NativeRequestScope,
        peer_id: Option<&str>,
        source: &DownloadSource,
        destination: ResourceDestination,
        control: &DownloadControl,
        progress: impl FnMut(u64, u64) + Send,
    ) -> Result<String, String> {
        let (path, overwrite) = match destination {
            ResourceDestination::Directory { directory, name } => (
                named_directory(&directory, &name)
                    .map_err(|error| error.to_string())?
                    .join(name),
                false,
            ),
            ResourceDestination::File(path) => (path, true),
        };
        if !path.is_absolute() {
            return Err("Absolute destination required".into());
        }
        let directory = path.parent().ok_or("Destination directory required")?;
        let mut stop = self.state.stop.clone();
        let prepare = async {
            control.wait_running().await?;
            let slot = self.state.remote_cache.reserve().await?.controlled(control);
            self.state.native_client_id()?;
            self.state
                .file_platform
                .authorize(path.to_str().ok_or("Invalid destination")?, true)
                .await
                .map_err(|error| error.to_string())?;
            if tokio::fs::metadata(&path)
                .await
                .is_ok_and(|metadata| !metadata.is_file())
            {
                return Err("Regular destination file required".into());
            }
            control.wait_running().await?;
            if let Some(peer_id) = peer_id {
                let (file, route) =
                    PeerResource::export(&self.state, peer_id, source, slot, directory, progress)
                        .await?;
                return Ok((Some(file), Some(route)));
            }
            let source = if let DownloadSource::Path(reference) = source {
                links::resolve_native_reference(&self.state, reference)
                    .await
                    .map_err(|error| error.to_string())?
            } else {
                let token = self.state.native_url_token()?;
                let key = plain_rs::features::sessions::token_key(&token)
                    .map_err(|error| error.to_string())?;
                let (_, id) = source.link(self.state.native_client_id()?, &key)?;
                if matches!(source, DownloadSource::Media(_)) {
                    links::resolve(&self.state, &id, content::Action::Download, None)
                        .await
                        .map_err(|error| error.to_string())?
                } else {
                    let archive = match source {
                        DownloadSource::Directory(_) => {
                            archive_downloads::directory(&self.state, &id).await
                        }
                        _ => archive_downloads::files(&self.state, &id).await,
                    }
                    .map_err(|error| format!("Archive unavailable: {error:?}"))?;
                    let reader = archive.reader;
                    return slot
                        .stage_stream_in(directory, reader.size, reader.into_stream(), progress)
                        .await
                        .map(|file| (Some(file), None));
                }
            };
            let content = content::read(
                &self.state,
                source,
                Options {
                    access_order: self.state.thumbnails.next_access_order(),
                    action: content::Action::Download,
                    size: None,
                    #[cfg(not(any(target_os = "android", target_os = "ios")))]
                    starts_view: false,
                },
            )
            .await
            .map_err(|error| error.to_string())?;
            let (source, _temporary) = match content {
                Content::File { path, .. } => (path, None),
                Content::Temporary { file, .. } => (file.0.clone(), Some(file)),
                _ => return Err("File export unavailable".into()),
            };
            if overwrite
                && path.exists()
                && plain_libs::utils::file_identity::same(&source, &path)
                    .map_err(|error| error.to_string())?
            {
                return Ok((None, None));
            }
            let input = tokio::fs::File::open(&source)
                .await
                .map_err(|error| error.to_string())?;
            let metadata = input.metadata().await.map_err(|error| error.to_string())?;
            if !metadata.is_file() {
                return Err("Regular source file required".into());
            }
            let size = metadata.len();
            let stream = futures_util::stream::try_unfold(
                (input, size),
                |(mut input, remaining)| async move {
                    if remaining == 0 {
                        return Ok::<_, String>(None);
                    }
                    let mut bytes = vec![0; remaining.min(MAX_RESOURCE_READ_BYTES as u64) as usize];
                    let count = input
                        .read(&mut bytes)
                        .await
                        .map_err(|error| error.to_string())?;
                    if count == 0 {
                        return Err("Resource ended before declared length".into());
                    }
                    bytes.truncate(count);
                    Ok(Some((
                        plain_libs::axum::body::Bytes::from(bytes),
                        (input, remaining - count as u64),
                    )))
                },
            );
            slot.stage_stream_in(directory, size, stream, progress)
                .await
                .map(|file| (Some(file), None))
        };
        let (temporary, peer) = tokio::select! {
            biased;
            _ = scope.wait_closed() => return Err("resource owner closed".into()),
            _ = stop.wait_for(|stopped| *stopped) => return Err("Rust core stopped".into()),
            result = async { let result = prepare.await?; control.wait_running().await?; Ok::<_,String>(result) } => result?,
        };
        self.state.native_client_id()?;
        if scope.is_closed() {
            return Err("resource owner closed".into());
        }
        let Some(mut temporary) = temporary else {
            return Ok(path.to_string_lossy().into_owned());
        };
        let state = self.state.clone();
        let scope = scope.clone();
        let control = control.clone();
        tokio::task::spawn_blocking(move || {
            loop {
                state.native_client_id()?;
                if scope.is_closed() {
                    return Err("resource owner closed".into());
                }
                if let Some(peer) = &peer {
                    peer.check_current(&state)
                        .map_err(crate::managed_peers::request_error)?;
                }
                let destination = if overwrite {
                    path.clone()
                } else {
                    plain_libs::utils::unique_path::unique_sibling(&path)
                        .map_err(|error| error.to_string())?
                };
                if control.canceled() {
                    return Err("Download canceled".into());
                }
                let result = if overwrite {
                    temporary.persist(&destination)
                } else {
                    temporary.persist_noclobber(&destination)
                };
                match result {
                    Ok(_) => return Ok(destination.to_string_lossy().into_owned()),
                    Err(error)
                        if !overwrite
                            && error.error.kind() == std::io::ErrorKind::AlreadyExists =>
                    {
                        temporary = error.file
                    }
                    Err(error) => return Err(error.to_string()),
                }
            }
        })
        .await
        .map_err(|error| error.to_string())?
    }
}
