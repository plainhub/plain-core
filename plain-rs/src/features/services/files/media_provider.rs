use crate::features::{
    enums::DataType,
    media::actions::{Action, Item, Outcome},
};
use crate::infrastructure::host::bridge::Host;
use plain_libs::serde_json::json;
use serde::{Deserialize, Serialize};
use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
};

#[derive(Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Row {
    id: String,
    path: String,
    trashed: bool,
    mime_type: String,
    volume_root: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Write<'a> {
    id: &'a str,
    expected_path: &'a str,
    expected_trash: bool,
    delete: bool,
    set_trash: Option<bool>,
    relative_path: Option<&'a str>,
    display_name: Option<&'a str>,
}
struct Planned {
    before: Row,
    destination: String,
    relative_path: Option<String>,
}
impl Planned {
    fn write(&self, action: Action) -> Write<'_> {
        Write {
            id: &self.before.id,
            expected_path: &self.before.path,
            expected_trash: self.before.trashed,
            delete: action == Action::Delete,
            set_trash: match action {
                Action::Trash => Some(true),
                Action::Restore => Some(false),
                _ => None,
            },
            relative_path: self.relative_path.as_deref(),
            display_name: Path::new(&self.destination).file_name().and_then(|name| name.to_str()),
        }
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Receipt {
    id: String,
    count: i32,
    row: Option<Row>,
}

pub async fn run(
    host: &Host,
    platform: &crate::features::services::files::platform::FilePlatform,
    kind: DataType,
    action: Action,
    ids: &[String],
    from_trash: bool,
    destination: &str,
    expected_path: Option<&str>,
) -> Result<Outcome, String> {
    let rows = rows(host, kind, ids, action == Action::Move).await?;
    if let Some(path) = expected_path {
        if rows.len() != 1 || rows[0].path != path {
            return Err("Selected media path changed".into());
        }
    }
    let destination = if action == Action::Move {
        let mut paths = rows.iter().map(|row| row.path.clone()).collect::<Vec<_>>();
        paths.push(destination.to_owned());
        platform
            .authorize_paths(&paths, true)
            .await
            .map_err(|error| error.to_string())?;
        let path = PathBuf::from(destination);
        Some(
            tokio::task::spawn_blocking(move || {
                std::fs::create_dir_all(&path).map_err(|error| error.to_string())?;
                path.canonicalize().map_err(|error| error.to_string())
            })
            .await
            .map_err(|error| error.to_string())??,
        )
    } else {
        None
    };
    let ids = ids.to_vec();
    let (planned, unchanged, mut failed) = tokio::task::spawn_blocking(move || {
        plan(kind, action, &ids, from_trash, destination.as_deref(), rows)
    })
    .await
    .map_err(|error| error.to_string())??;
    if planned.is_empty() {
        return Ok(Outcome {
            successful: unchanged,
            failed_ids: failed,
        });
    }
    if action == Action::Move {
        return move_files(
            platform,
            kind,
            planned,
            Outcome {
                successful: unchanged,
                failed_ids: failed,
            },
        )
        .await;
    }
    let receipts = write_rows(host, kind, action, &planned).await?;
    let successful = tokio::task::spawn_blocking(move || {
        evaluate(action, planned, receipts, &mut failed).map(|mut successful| {
            successful.extend(unchanged);
            Outcome {
                successful,
                failed_ids: failed,
            }
        })
    })
    .await
    .map_err(|error| error.to_string())??;
    Ok(successful)
}

async fn write_rows(
    host: &Host,
    kind: DataType,
    action: Action,
    planned: &[Planned],
) -> Result<Vec<Receipt>, String> {
    let writes: Vec<_> = planned.iter().map(|item| item.write(action)).collect();
    plain_libs::serde_json::from_value(
        host.call(
            "mediaProviderWrite",
            json!({"type":kind.kind(),"writes":writes}),
        )
        .await?,
    )
    .map_err(|error| error.to_string())
}

async fn move_files(
    platform: &super::platform::FilePlatform,
    kind: DataType,
    planned: Vec<Planned>,
    mut outcome: Outcome,
) -> Result<Outcome, String> {
    use crate::features::files::moves::{Binding, rebind_with_aliases};

    let mut bindings = Vec::new();
    for group in planned.chunks(64) {
        let receipts = write_rows(&platform.host, kind, Action::Move, group).await?;
        if receipts.len() != group.len() {
            return Err("Missing media move receipts".into());
        }
        let mut batch = Vec::new();
        for (item, receipt) in group.iter().zip(receipts) {
            if receipt.id != item.before.id {
                return Err("Unexpected media move receipt".into());
            }
            if receipt.count == 0 {
                let source = Path::new(&item.before.path);
                let destination = Path::new(&item.destination);
                if !source.symlink_metadata().is_ok_and(|info| info.is_file())
                    || !destination.symlink_metadata().is_err_and(|error| error.kind() == std::io::ErrorKind::NotFound)
                {
                    outcome.failed_ids.push(receipt.id);
                    continue;
                }
                if let Err(error) = tokio::fs::rename(source, destination).await {
                    log::warn!("Media move failed for {}: {error}", receipt.id);
                    outcome.failed_ids.push(receipt.id);
                    continue;
                }
            }
            batch.push(item);
        }
        if batch.is_empty() {
            continue;
        }
        let paths = batch
            .iter()
            .flat_map(|item| [item.destination.clone(), item.before.path.clone()])
            .collect::<Vec<_>>();
        platform
            .scan(&paths)
            .await
            .map_err(|error| error.to_string())?;
        let rows = platform
            .identities(&paths)
            .await
            .map_err(|error| error.to_string())?;
        for item in batch {
            let id = &item.before.id;
            let source = &item.before.path;
            let destination = &item.destination;
            let target = rows
                .iter()
                .find(|row| row.path == *destination && row.media_type == kind.kind());
            let Some(target) = target.filter(|_| !rows.iter().any(|row| row.path == *source))
            else {
                log::warn!("Media index did not confirm move for {id}");
                outcome.failed_ids.push(id.clone());
                continue;
            };
            if !tokio::fs::metadata(destination)
                .await
                .is_ok_and(|info| info.is_file())
                || tokio::fs::try_exists(source)
                    .await
                    .map_err(|error| error.to_string())?
            {
                outcome.failed_ids.push(id.clone());
                continue;
            }
            if target.file_id != *id {
                bindings.push(Binding {
                    media_type: kind.kind(),
                    source_id: id.clone(),
                    destination_id: target.file_id.clone(),
                    source_path: source.clone(),
                    destination_path: destination.clone(),
                });
            }
            outcome.successful.push(Item {
                id: id.clone(),
                path: source.clone(),
                destination_path: destination.clone(),
                destination_id: Some(target.file_id.clone()),
            });
        }
    }
    if !bindings.is_empty() {
        let db = platform.db.clone();
        tokio::task::spawn_blocking(move || {
            let first = &bindings[0];
            let aliases = bindings[1..]
                .iter()
                .map(|b| (b.source_path.clone(), b.destination_path.clone()))
                .collect::<Vec<_>>();
            rebind_with_aliases(
                &db,
                &bindings,
                &first.source_path,
                &first.destination_path,
                &aliases,
            )
        })
        .await
        .map_err(|error| error.to_string())?
        .map_err(|error| error.to_string())?;
    }
    Ok(outcome)
}

async fn rows(
    host: &Host,
    kind: DataType,
    ids: &[String],
    include_volumes: bool,
) -> Result<Vec<Row>, String> {
    plain_libs::serde_json::from_value(
        host.call(
            "mediaProviderRows",
            json!({"type":kind.kind(),"ids":ids,"includeVolumes":include_volumes}),
        )
        .await?,
    )
    .map_err(|error| error.to_string())
}

pub(super) async fn source_paths(
    host: &Host,
    kind: DataType,
    action: Action,
    ids: &[String],
) -> Result<Vec<String>, String> {
    let mut paths = Vec::with_capacity(ids.len());
    for batch in ids.chunks(500) {
        let (planned, _, failed) = plan(
            kind,
            action,
            batch,
            action != Action::Trash,
            None,
            rows(host, kind, batch, false).await?,
        )?;
        if !failed.is_empty() {
            return Err("Media trash selection changed".into());
        }
        paths.extend(planned.into_iter().map(|item| item.before.path));
    }
    Ok(paths)
}

fn plan(
    kind: DataType,
    action: Action,
    ids: &[String],
    from_trash: bool,
    destination: Option<&Path>,
    rows: Vec<Row>,
) -> Result<(Vec<Planned>, Vec<Item>, Vec<String>), String> {
    let expected: HashSet<_> = ids.iter().collect();
    let mut facts = HashMap::new();
    for row in rows {
        if !expected.contains(&row.id) || facts.insert(row.id.clone(), row).is_some() {
            return Err("Invalid media provider rows".into());
        }
    }
    let mut planned = Vec::new();
    let mut unchanged = Vec::new();
    let mut failed = Vec::new();
    let mut reserved = HashSet::new();
    for id in ids {
        let item = (|| -> Result<Option<Planned>, String> {
            let before = facts.remove(id).ok_or("Media row not found")?;
            if !Path::new(&before.path).is_absolute()
                || (kind == DataType::Doc
                    && !plain_libs::media::documents::is_document_mime(&before.mime_type))
            {
                return Err("Invalid media provider row".into());
            }
            let mut target = String::new();
            let mut relative_path = None;
            match action {
                Action::Delete if before.trashed != from_trash => {
                    return Err("Media trash state changed".into());
                }
                Action::Trash | Action::Restore => {
                    let trashed = action == Action::Trash;
                    if before.trashed == trashed {
                        return Err("Media trash state unchanged".into());
                    }
                }
                Action::Move => {
                    let source = Path::new(&before.path);
                    let destination = destination.ok_or("Media destination required")?;
                    if before.trashed || !source.symlink_metadata().is_ok_and(|info| info.is_file())
                    {
                        return Err("Media source is not movable".into());
                    }
                    if source
                        .parent()
                        .ok_or("Media source parent required")?
                        .canonicalize()
                        .map_err(|error| error.to_string())?
                        == destination
                    {
                        // Already in the destination folder: a no-op success without any provider write.
                        unchanged.push(Item {
                            id: before.id,
                            destination_path: before.path.clone(),
                            destination_id: None,
                            path: before.path,
                        });
                        return Ok(None);
                    }
                    let root = Path::new(
                        before
                            .volume_root
                            .as_deref()
                            .ok_or("Media storage volume required")?,
                    )
                    .canonicalize()
                    .map_err(|error| error.to_string())?;
                    if !source.starts_with(&root) || !destination.starts_with(&root) {
                        return Err("Media move must stay in its storage volume".into());
                    }
                    let path = plain_libs::utils::unique_path::unique_sibling_excluding(
                        &destination.join(source.file_name().ok_or("Media file name required")?),
                        |path| reserved.contains(path),
                    )
                    .map_err(|error| error.to_string())?;
                    let relative = destination.strip_prefix(&root).map_err(|error| error.to_string())?;
                    relative_path = Some(format!("{}/", relative.display()));
                    reserved.insert(path.clone());
                    target = path.to_string_lossy().into_owned();
                }
                _ => {}
            }
            Ok(Some(Planned {
                before,
                destination: target,
                relative_path,
            }))
        })();
        match item {
            Ok(Some(item)) => planned.push(item),
            Ok(None) => {}
            Err(error) => {
                log::warn!("Media operation failed for {id}: {error}");
                failed.push(id.clone());
            }
        }
    }
    Ok((planned, unchanged, failed))
}

fn evaluate(
    action: Action,
    planned: Vec<Planned>,
    receipts: Vec<Receipt>,
    failed: &mut Vec<String>,
) -> Result<Vec<Item>, String> {
    let expected: HashSet<_> = planned.iter().map(|item| item.before.id.clone()).collect();
    let mut facts = HashMap::new();
    for receipt in receipts {
        if !expected.contains(&receipt.id) || facts.insert(receipt.id.clone(), receipt).is_some() {
            return Err("Invalid media write receipts".into());
        }
    }
    let mut successful = Vec::new();
    for item in planned {
        let changed = facts
            .remove(&item.before.id)
            .filter(|receipt| receipt.count > 0)
            .is_some_and(|receipt| match action {
                Action::Delete => receipt.row.is_none(),
                Action::Trash | Action::Restore => receipt.row.as_ref().is_some_and(|row| {
                    row.id == item.before.id && row.trashed == (action == Action::Trash)
                }),
                Action::Move => unreachable!(),
            });
        if changed {
            successful.push(Item {
                id: item.before.id,
                path: item.before.path,
                destination_path: item.destination,
                destination_id: None,
            });
        } else {
            failed.push(item.before.id);
        }
    }
    Ok(successful)
}

#[cfg(test)]
#[path = "../../../../../tests/plain-rs/unit/features/services/files/media_provider.rs"]
mod tests;
