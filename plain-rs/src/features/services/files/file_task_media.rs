use crate::features::files::moves::Binding;
use crate::features::services::files::file_task_walk::FileWalker;
use crate::features::services::files::platform::FilePlatform;
use plain_libs::anyhow::{Result, anyhow, bail};
use plain_libs::utils::file_path::index_text;
use std::{collections::HashSet, path::Path};

pub use crate::features::files::tasks::Identity;
use crate::features::files::tasks::{FileTaskOp, MoveSnapshot};
pub(super) async fn lookup(platform: &FilePlatform, paths: &[String]) -> Result<Vec<Identity>> {
    let rows = platform.identities(paths).await?;
    validate(&rows, paths)?;
    Ok(rows)
}

pub fn validate(rows: &[Identity], paths: &[String]) -> Result<()> {
    let mut seen = HashSet::new();
    for row in rows {
        if !matches!(row.media_type, 1 | 2 | 3 | 22 | 24)
            || row.file_id.is_empty()
            || !paths.contains(&row.path)
            || !seen.insert(&row.path)
        {
            bail!("invalid native media identity receipt");
        }
    }
    Ok(())
}

pub async fn normalized(path: &Path) -> Result<String> {
    let parent = tokio::fs::canonicalize(
        path.parent()
            .ok_or_else(|| anyhow!("missing file parent"))?,
    )
    .await?;
    Ok(parent
        .join(
            path.file_name()
                .ok_or_else(|| anyhow!("missing file name"))?,
        )
        .to_str()
        .ok_or_else(|| anyhow!("invalid path encoding"))?
        .to_owned())
}
pub(super) fn catalog_identities(rows: Vec<crate::infrastructure::db::files::CatalogPath>) -> Vec<Identity> {
    rows.into_iter()
        .filter(|row| row.available && !row.missing && !row.trashed)
        .map(|row| Identity { media_type: row.data_type, file_id: row.id, path: row.path })
        .collect()
}
pub async fn prepare(platform: &FilePlatform, op: &FileTaskOp) -> Result<MoveSnapshot> {
    let root = normalized(Path::new(&op.src)).await?;
    let provider = platform.host.uses_system_media_catalog();
    if !provider && !op.overwrite {
        return Ok(MoveSnapshot { root, items: Vec::new() });
    }
    let mut walker = if provider { FileWalker::new(Path::new(&root)) } else { FileWalker::entries(Path::new(&root)) };
    let mut paths = Vec::new();
    let mut items = Vec::new();
    while let Some(path) = walker.next().await? {
        paths.push(path.into_os_string().into_string().map_err(|_| anyhow!("invalid source encoding"))?);
        if paths.len() == 128 {
            items.extend(lookup(platform, &paths).await?);
            paths.clear();
        }
    }
    if !paths.is_empty() {
        items.extend(lookup(platform, &paths).await?);
    }
    Ok(MoveSnapshot { root, items })
}
pub(super) fn moved_path(path: &str, source: &str, destination: &str) -> Result<String> {
    let path = index_text(path);
    let source = index_text(source);
    let relative = Path::new(&path).strip_prefix(&source)?;
    if relative.as_os_str().is_empty() {
        return Ok(destination.to_owned());
    }
    Ok(Path::new(destination).join(relative).to_string_lossy().into_owned())
}
pub struct MediaMoveBindings {
    pub bindings: Vec<Binding>,
    pub source_root: String,
    pub destination_root: String,
}
pub async fn resolve(platform: &FilePlatform, destination: &str, snapshot: &MoveSnapshot) -> Result<MediaMoveBindings> {
    let destination = normalized(Path::new(destination)).await?;
    let mut bindings = Vec::new();
    for batch in snapshot.items.chunks(128) {
        let paths = batch
            .iter()
            .map(|row| moved_path(&row.path, &snapshot.root, &destination))
            .collect::<Result<Vec<_>>>()?;
        let rows = lookup(platform, &paths).await?;
        for (source, path) in batch.iter().zip(paths) {
            let target = rows
                .iter()
                .find(|row| row.path == path && row.media_type == source.media_type)
                .ok_or_else(|| anyhow!("moved media identity missing: {path}"))?;
            bindings.push(Binding {
                media_type: source.media_type,
                source_id: source.file_id.clone(),
                destination_id: target.file_id.clone(),
                source_path: source.path.clone(),
                destination_path: path,
            });
        }
    }
    Ok(MediaMoveBindings {
        bindings,
        source_root: snapshot.root.clone(),
        destination_root: destination,
    })
}

pub async fn identities(platform: &FilePlatform, paths: &[String]) -> Result<Vec<Identity>> {
    let mut items = Vec::new();
    for batch in paths.chunks(128) {
        items.extend(lookup(platform, batch).await?);
    }
    Ok(items)
}
pub fn deleted_items(items: Vec<Identity>, paths: &[String]) -> Vec<crate::features::files::deletes::Item> {
    let paths = paths.iter().collect::<HashSet<_>>();
    items.into_iter().filter(|item| paths.contains(&item.path))
        .map(|item| crate::features::files::deletes::Item {
            media_type: item.media_type,
            id: item.file_id,
            path: item.path,
        })
        .collect()
}

#[cfg(test)]
#[path = "../../../../../tests/plain-rs/unit/features/services/files/file_task_media.rs"]
mod tests;
