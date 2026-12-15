use super::super::{file_access, media_index, media_scan_policy::Policy};
use crate::features::files::index_scope::{Scope, component_eq, normalized, under};
use crate::features::media::catalog_paths;
use plain_libs::platform::volumes::{self, Volume};
use std::{path::PathBuf, sync::Arc};
use tokio::sync::{mpsc, watch};

pub(super) async fn resolve_root(
    state: &crate::runtime::Runtime,
    reference: &str,
    scope: Option<&Scope>,
    unavailable_volumes: &[String],
) -> Result<(PathBuf, Volume), String> {
    let root = file_access::resolve_native(state, reference)
        .await
        .map_err(|error| format!("{reference}: {error}"))?;
    let root = tokio::fs::canonicalize(root)
        .await
        .map_err(|error| format!("{reference}: {error}"))?;
    if !root.is_dir() {
        return Err("Real scan directory required".into());
    }
    if scope.is_some_and(|scope| !scope.contains_entry(&root, true)) {
        return Err("File excluded from scanning".into());
    }
    let volume = volumes::locate(&root)
        .map_err(|error| format!("{reference}: {error}"))?
        .volume;
    let root_path = normalized(&root);
    let volume_path = normalized(&volume.path);
    if unavailable_volumes
        .iter()
        .any(|offline| under(&root_path, offline) && !component_eq(offline, &volume_path))
    {
        return Err(format!("File source volume is offline: {reference}"));
    }
    Ok((root, volume))
}

pub(super) fn entries(
    root: PathBuf,
    data_directory: PathBuf,
    policy: Arc<Policy>,
    background: bool,
    canceled: watch::Receiver<bool>,
    stopped: watch::Receiver<bool>,
) -> (
    mpsc::Receiver<PathBuf>,
    tokio::task::JoinHandle<Result<Vec<PathBuf>, String>>,
) {
    let (send, receive) = mpsc::channel(32);
    let task = tokio::task::spawn_blocking(move || {
        let mut skipped_roots = Vec::new();
        let mut protected_roots = Vec::new();
        plain_libs::file_walk::walk_entries_with_skipped(
            &root,
            |path| {
                if background && catalog_paths::requires_foreground_scan(path) {
                    protected_roots.push(path.to_owned());
                    return true;
                }
                !media_index::accepts(
                    path,
                    policy.scope.as_ref(),
                    &data_directory,
                    &policy.cache_directory,
                    &policy.excluded_roots,
                )
            },
            || {
                *canceled.borrow()
                    || canceled.has_changed().is_err()
                    || *stopped.borrow()
                    || stopped.has_changed().is_err()
            },
            |path| {
                send.blocking_send(path.to_owned())
                    .map_err(|_| plain_libs::anyhow::anyhow!("File scan receiver closed"))
            },
            |path| skipped_roots.push(path.to_owned()),
        )
        .map_err(|error| error.to_string())?;
        if skipped_roots.contains(&root) {
            return Err(format!(
                "{}: {}",
                root.display(),
                std::io::ErrorKind::PermissionDenied
            ));
        }
        skipped_roots.extend(protected_roots);
        Ok(skipped_roots)
    });
    (receive, task)
}
