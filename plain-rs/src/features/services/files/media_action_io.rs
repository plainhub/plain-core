use crate::features::capability::Capability;
use crate::features::enums::DataType;
use crate::features::files::trash::Trash;
use crate::features::media::actions::Action;
use crate::features::media::actions::Item;
use crate::features::media::actions::Outcome;
use crate::infrastructure::db::Db;
use crate::infrastructure::error::DomainError;
use crate::infrastructure::error::DomainResult;
use crate::infrastructure::host::bridge::Host;
use std::path::{Path, PathBuf};
#[cfg(feature = "runtime-media")]
use std::sync::Arc;

#[cfg(any(target_os = "android", target_os = "ios"))]
const FILESYSTEM: &[Capability] = &[];
#[cfg(not(any(target_os = "android", target_os = "ios")))]
const FILESYSTEM: &[Capability] = &[Capability::MediaMove];

pub fn capabilities() -> &'static [Capability] {
    FILESYSTEM
}

pub async fn capability_list(host: &Host) -> plain_libs::anyhow::Result<Vec<Capability>> {
    use crate::features::services::capabilities;
    if FILESYSTEM.is_empty() || host.uses_system_media_catalog() {
        return capabilities::snapshot(host).await;
    }
    Ok(FILESYSTEM.to_vec())
}

enum Backend {
    Provider(Outcome),
    Files {
        from_trash: bool,
        destination: String,
        trash: Option<Trash>,
        #[cfg(feature = "runtime-media")]
        scans: Arc<crate::features::services::files::media_scans::MediaScans>,
    },
}
pub struct Operation {
    kind: DataType,
    action: Action,
    ids: Vec<String>,
    backend: Backend,
}

impl Operation {
    pub async fn prepare(
        host: &Host,
        platform: &crate::features::services::files::platform::FilePlatform,
        kind: DataType,
        action: Action,
        ids: Vec<String>,
        from_trash: bool,
        destination: String,
        expected_path: Option<String>,
        #[cfg(feature = "runtime-media")] scans: Arc<
            crate::features::services::files::media_scans::MediaScans,
        >,
    ) -> Result<Self, String> {
        let backend = if host.uses_system_media_catalog() {
            Backend::Provider(
                crate::features::services::files::media_provider::run(
                    host,
                    platform,
                    kind,
                    action,
                    &ids,
                    from_trash,
                    &destination,
                    expected_path.as_deref(),
                )
                .await?,
            )
        } else {
            Backend::Files {
                from_trash,
                destination,
                trash: (action == Action::Trash || from_trash).then(|| Trash::new(platform.db.clone())),
                #[cfg(feature = "runtime-media")]
                scans,
            }
        };
        Ok(Self {
            kind,
            action,
            ids,
            backend,
        })
    }

    pub fn complete<T>(
        self,
        db: &Db,
        finish: impl FnOnce(Outcome) -> DomainResult<T>,
    ) -> DomainResult<T> {
        let commit = |outcome| {
            crate::features::media::actions::validate(self.kind, self.action, &self.ids, &outcome)?;
            finish(outcome)
        };
        match self.backend {
            Backend::Provider(outcome) => commit(outcome),
            Backend::Files {
                from_trash,
                destination,
                trash,
                #[cfg(feature = "runtime-media")]
                scans,
            } => {
                let run = || {
                    commit(files(
                        db,
                        self.kind,
                        self.action,
                        &self.ids,
                        from_trash,
                        &destination,
                        trash.as_ref(),
                    )?)
                };
                #[cfg(feature = "runtime-media")]
                {
                    scans
                        .record_completion(|| Ok(run()))
                        .map_err(DomainError::Other)?
                }
                #[cfg(not(feature = "runtime-media"))]
                {
                    run()
                }
            }
        }
    }
}

fn files(
    db: &Db,
    kind: DataType,
    action: Action,
    ids: &[String],
    from_trash: bool,
    destination: &str,
    trash: Option<&Trash>,
) -> DomainResult<Outcome> {
    if !matches!(action, Action::Delete | Action::Move) && trash.is_none() {
        return Err(DomainError::Other(
            "Unsupported filesystem media operation".into(),
        ));
    }
    let destination = if action == Action::Move {
        let path = PathBuf::from(destination);
        crate::features::services::files::platform::authorize_native(&path, true)
            .map_err(|error| DomainError::Other(error.to_string()))?;
        std::fs::create_dir_all(&path).map_err(|error| DomainError::Other(error.to_string()))?;
        Some(
            path.canonicalize()
                .map_err(|error| DomainError::Other(error.to_string()))?,
        )
    } else {
        None
    };
    let mut rows = vec![None; ids.len()];
    db.with_conn(|connection| {
        let mut stmt = connection.prepare("SELECT j.key,c.path,c.trashed FROM json_each(?1) j
            CROSS JOIN file_catalog c ON c.id=j.value WHERE c.data_type=?2")?;
        let mut matches = stmt.query(plain_libs::rusqlite::params![crate::infrastructure::db::json_param(ids)?,kind.kind()])?;
        while let Some(row) = matches.next()? {
            rows[row.get::<_,i64>(0)? as usize] = Some((row.get::<_,String>(1)?,row.get::<_,bool>(2)?));
        }
        Ok::<_,plain_libs::rusqlite::Error>(())
    })?;
    let mut outcome = Outcome {
        successful: Vec::new(),
        failed_ids: Vec::new(),
    };
    for (id, row) in ids.iter().zip(rows) {
        let changed = (|| -> Result<Item, String> {
            let (path, trashed) = row.ok_or("Media file not found")?;
            if let Some(asset_id) = super::photo_catalog::system_id(id) {
                if path.strip_prefix("ph://") != Some(asset_id) || action == Action::Move || trashed != from_trash {
                    return Err("Invalid system photo operation".into());
                }
                return Ok(Item { id: id.clone(), path, destination_path: String::new(), destination_id: None });
            }
            let source = Path::new(&path);
            if !source.is_absolute()
                || !std::fs::symlink_metadata(source)
                    .map_err(|error| error.to_string())?
                    .file_type()
                    .is_file()
            {
                return Err("Regular media file required".into());
            }
            crate::features::services::files::platform::authorize_native(source, true)
                .map_err(|error| error.to_string())?;
            let destination_path = match action {
                Action::Delete => {
                    if !trashed {
                        return Err("Media is not in trash".into());
                    }
                    let store = trash.ok_or("Filesystem trash required")?;
                    let item = store.resolve_item(&path)
                        .map_err(|error| error.to_string())?
                        .ok_or("Media trash item not found")?;
                    tokio::runtime::Handle::current()
                        .block_on(store.remove_trashed_payload(&item))
                        .map_err(|error| error.to_string())?;
                    String::new()
                }
                Action::Move => {
                    if trashed {
                        return Err("Trashed media is not movable".into());
                    }
                    let target = destination.as_ref().ok_or("Media destination required")?;
                    if source
                        .parent()
                        .ok_or("Media source parent required")?
                        .canonicalize()
                        .map_err(|error| error.to_string())?
                        == *target
                    {
                        // Already in the destination folder: a no-op success that leaves the file untouched.
                        path.clone()
                    } else {
                        let base = target.join(source.file_name().ok_or("Media file name required")?);
                        loop {
                            let candidate = plain_libs::utils::unique_path::unique_sibling(&base)
                                .map_err(|error| error.to_string())?;
                            match tokio::runtime::Handle::current()
                                .block_on(plain_libs::filesystem::rename(source, &candidate))
                            {
                                Ok(()) => break candidate.to_string_lossy().into_owned(),
                                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {
                                    continue;
                                }
                                Err(error) => return Err(error.to_string()),
                            }
                        }
                    }
                }
                Action::Trash => {
                    if trashed {
                        return Err("Media is already in trash".into());
                    }
                    let store = trash.ok_or("Unsupported filesystem media operation")?;
                    store.trash_blocking(vec![path.clone()], None)
                        .map_err(|error| error.to_string())?
                        .pop()
                        .ok_or("Missing trash destination")?
                }
                Action::Restore => {
                    if !trashed {
                        return Err("Media is not in trash".into());
                    }
                    let store = trash.ok_or("Unsupported filesystem media operation")?;
                    let prepared = store.prepare_restore(id).map_err(|error| error.to_string())?;
                    crate::features::services::files::platform::authorize_native(
                        Path::new(&prepared.item.original_path), true,
                    ).map_err(|error| error.to_string())?;
                    store.restore_blocking(prepared).map_err(|error| error.to_string())?.path
                }
            };
            Ok(Item {
                id: id.clone(),
                path,
                destination_path,
                destination_id: None,
            })
        })();
        match changed {
            Ok(item) => outcome.successful.push(item),
            Err(error) => {
                log::warn!("Media operation failed for {id}: {error}");
                outcome.failed_ids.push(id.clone());
            }
        }
    }
    Ok(outcome)
}

#[cfg(test)]
#[path = "../../../../../tests/plain-rs/unit/features/services/files/media_action_io.rs"]
mod tests;
