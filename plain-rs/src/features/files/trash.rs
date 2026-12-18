use crate::infrastructure::db::Db;
use crate::infrastructure::db::files::PathChange;
use plain_libs::anyhow::{Context, Result, anyhow, bail, ensure};
use plain_libs::chrono::{DateTime, Datelike, Utc};
use plain_libs::platform::mountinfo::CleanPath;
use plain_libs::platform::volumes::Location;
use plain_libs::rusqlite::OptionalExtension;
use std::collections::{HashMap, HashSet};

mod info;
use info::TrashInfo;
#[cfg(unix)]
use std::os::unix::fs::{DirBuilderExt, MetadataExt};
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock as Lazy, Mutex};

#[derive(Debug, Clone)]
pub struct TrashItem {
    pub id: String,
    pub original_path: String,
    pub disk: String,
    pub path: PathBuf,
}

impl TrashItem {
    pub fn name(&self) -> &str {
        Path::new(&self.original_path).file_name().and_then(|name| name.to_str()).unwrap_or("")
    }
}

#[derive(Clone)]
pub struct Trash {
    db: Arc<Db>,
}

pub(crate) struct RestoredItem {
    pub path: String,
    pub indexed_directory: Option<Vec<crate::infrastructure::db::FileKind>>,
}

pub(crate) struct PreparedRestore {
    pub item: TrashItem,
    target: Location,
    info: TrashInfo,
    rebuild: bool,
}

struct CatalogTrashRow {
    id: String,
    path: String,
    original_path: String,
}

fn trash_item(
    id: String,
    path: String,
    original_path: String,
) -> plain_libs::rusqlite::Result<TrashItem> {
    let path = PathBuf::from(path);
    let disk = payload_disk(&path).ok_or(plain_libs::rusqlite::Error::InvalidQuery)?;
    Ok(TrashItem {
        id,
        original_path,
        disk,
        path,
    })
}

impl Trash {
    pub fn new(db: Arc<Db>) -> Self {
        Self { db }
    }

    pub fn load_item(&self, id: &str) -> Result<Option<TrashItem>> {
        Ok(self.db.with_conn(|conn| {
            conn.query_row(
                "SELECT id,path,original_path FROM file_catalog WHERE id=?1 AND trashed=1 AND volume_id<>'photos'",
                [id],
                |row| trash_item(row.get(0)?, row.get(1)?, row.get(2)?),
            )
            .optional()
        })?)
    }

    pub async fn trash_paths(&self, paths: Vec<String>) -> Result<Vec<String>> {
        self.trash_paths_with_media_type(paths, None).await
    }

    pub(crate) async fn trash_paths_with_media_type(
        &self,
        paths: Vec<String>,
        media_type: Option<crate::features::enums::DataType>,
    ) -> Result<Vec<String>> {
        let trash = self.clone();
        tokio::task::spawn_blocking(move || trash.trash_blocking(paths, media_type)).await?
    }

    pub(crate) fn trash_blocking(
        &self,
        paths: Vec<String>,
        media_type: Option<crate::features::enums::DataType>,
    ) -> Result<Vec<String>> {
        let mut result = Vec::with_capacity(paths.len());
        for raw in paths {
            let location = crate::infrastructure::db::files::locate(&raw)?;
            let source = &location.path;
            validate_trashable_path(source)?;
            let metadata = std::fs::symlink_metadata(source)?;
            let source_text = source.to_str().context("Invalid file path encoding")?;
            let id = if let Some(media_type) = media_type {
                ensure!(
                    metadata.file_type().is_file(),
                    "Regular media file required"
                );
                let media = crate::features::media::file_metadata::read(
                    source,
                    media_type,
                    plain_libs::media::image_io::file_dimensions,
                )?;
                self.db.record_media_file_reads(&[media])?.remove(0).id
            } else {
                self.db
                    .record_file_paths(&[source_text.into()], None)?
                    .remove(0)
                    .id
            };
            let kind = if metadata.is_dir() { "dir" } else { "file" };
            let mount = location
                .volume
                .path
                .to_str()
                .context("Invalid volume path encoding")?;
            let name = source
                .file_name()
                .and_then(|name| name.to_str())
                .context("File name required")?;
            let now = Utc::now();
            let relative = compute_bucket_rel_path(kind, &id, name, now);
            let info = TrashInfo::new(&location, relative, now)?;
            let disk = writable_disk(source, mount, |disk| {
                prepare_trash_parent(disk, &info.trash_path)?;
                prepare_trash_parent(disk, "info/record.json")
            })?;
            let destination = abs_trash_path(&disk, &info.trash_path);
            let target = destination
                .to_str()
                .context("Invalid trash path encoding")?;
            let lock = lock_for_disk(&disk);
            let _guard = lock.blocking_lock();
            self.db
                .prepare_file_path_change(&id, source_text, target, PathChange::Trash)?;
            if let Err(error) = info.write(&disk, &id) {
                self.db
                    .key_values()
                    .remove(format!("file_path_change:{id}"))?;
                return Err(error);
            }
            if let Err(error) = rename_no_replace(source, &destination) {
                self.db
                    .key_values()
                    .remove(format!("file_path_change:{id}"))?;
                info::remove(&disk, &id)?;
                return Err(error.into());
            }
            self.db
                .finish_file_path_change(source_text, target, PathChange::Trash, true, Some(&id))?;
            result.push(target.into());
        }
        Ok(result)
    }

    pub(crate) fn prepare_restore(&self, reference: &str) -> Result<PreparedRestore> {
        let (mut item, rebuild) = if let Some(item) = self.resolve_item(reference)? {
            (item, false)
        } else {
            let path = Path::new(reference).clean_path();
            let id = validate_restore_path(&path)?;
            ensure!(path.is_absolute(), "Trash item not found");
            plain_libs::utils::uuid::Uuid::parse_str(&id).context("Invalid trash file ID")?;
            let disk = payload_disk(&path).context("Trash item not found")?;
            (TrashItem { id, original_path: String::new(), disk, path }, true)
        };
        let info = TrashInfo::read(&item)?;
        let target = info.target(&item)?;
        item.original_path = target.path.to_str().context("Invalid restore path encoding")?.to_owned();
        Ok(PreparedRestore { item, target, info, rebuild })
    }

    pub(crate) fn restore_blocking(&self, prepared: PreparedRestore) -> Result<RestoredItem> {
        let PreparedRestore { item, target, info, rebuild } = prepared;
        let lock = lock_for_disk(&item.disk);
        let _guard = lock.blocking_lock();
        ensure!(info.target(&item)? == target, "Restore location changed");
        if rebuild {
            info.rebuild_index(&self.db, &item, &target)?;
        }
        std::fs::create_dir_all(target.path.parent().context("Restore parent required")?)?;
        let destination = plain_libs::utils::unique_path::unique_sibling(&target.path)?;
        let source = item.path.to_str().context("Invalid trash path encoding")?;
        let target = destination.to_str().context("Invalid restore path encoding")?;
        self.db.prepare_file_path_change(&item.id, source, target, PathChange::Restore)?;
        if let Err(error) = rename_no_replace(&item.path, &destination) {
            self.db.key_values().remove(format!("file_path_change:{}", item.id))?;
            return Err(error.into());
        }
        let update = self.db.finish_file_path_change(source, target, PathChange::Restore, true, Some(&item.id))?;
        info::remove(&item.disk, &item.id)?;
        Ok(RestoredItem {
            path: target.to_owned(),
            indexed_directory: match update {
                crate::infrastructure::db::files::PathUpdate::Directory(kinds) if !rebuild => Some(kinds),
                _ => None,
            },
        })
    }

    #[cfg(test)]
    async fn restore_paths(&self, paths: Vec<String>) -> Result<Vec<String>> {
        let mut restored = Vec::with_capacity(paths.len());
        for reference in paths {
            let trash = self.clone();
            let item = tokio::task::spawn_blocking(move || {
                trash.restore_blocking(trash.prepare_restore(&reference)?)
            }).await??;
            restored.push(item.path);
        }
        Ok(restored)
    }

    pub(crate) async fn delete_item(&self, item: &TrashItem) -> Result<()> {
        self.remove_trashed_payload(item).await?;
        let root = item.path.to_str().context("Invalid trash path encoding")?.to_owned();
        let db = self.db.clone();
        tokio::task::spawn_blocking(move || crate::features::files::deletes::cleanup(&db, &[], &[], &[root])).await??;
        Ok(())
    }

    pub(crate) async fn remove_trashed_payload(&self, item: &TrashItem) -> Result<()> {
        let lock = lock_for_disk(&item.disk);
        let _guard = lock.lock().await;
        validate_trash_root(&trash_root(&item.disk))?;
        info::validate_payload_parents(item)?;
        plain_libs::filesystem::remove(&item.path).await?;
        info::remove(&item.disk, &item.id)
    }

    pub fn resolve_item(&self, reference: &str) -> Result<Option<TrashItem>> {
        let id = validate_restore_path(Path::new(reference))?;
        let item = self.load_item(&id)?;
        if Path::new(reference).is_absolute()
            && item
                .as_ref()
                .is_some_and(|item| item.path != Path::new(reference).clean_path())
        {
            bail!("Trash path does not match file identity");
        }
        Ok(item)
    }

    fn catalog_trash_rows(&self) -> plain_libs::rusqlite::Result<Vec<CatalogTrashRow>> {
        self.db.with_conn(|conn| {
            let mut volumes = conn.prepare(
                "SELECT id,path FROM volumes WHERE is_available=1 AND id<>'photos'",
            )?;
            let mut next = conn.prepare(
                "SELECT id,path,original_path,missing
                 FROM files INDEXED BY idx_files_volume_id_path_missing_trashed
                 WHERE volume_id=?1 AND trashed_at IS NOT NULL AND path>=?2 AND (?3 OR path>?2)
                 ORDER BY path,missing LIMIT 1",
            )?;
            let mut rows = Vec::new();
            for volume in volumes.query_map([], |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?)))? {
                let (volume_id, volume) = volume?;
                let prefix = format!("{}/", volume.trim_end_matches('/'));
                let mut cursor = String::new();
                let mut inclusive = true;
                let mut roots = HashSet::<String>::new();
                while let Some((id, path, original_path, missing)) = next
                    .query_row(plain_libs::rusqlite::params![volume_id, cursor, inclusive], |row| {
                        Ok((row.get(0)?, row.get::<_, String>(1)?, row.get::<_, String>(2)?, row.get::<_, bool>(3)?))
                    })
                    .optional()?
                {
                    if let Some(parent) = path.match_indices('/').find_map(|(end, _)| roots.get(&path[..end])) {
                        // ASCII '0' is the first boundary after the parent's '/' prefix.
                        cursor = format!("{parent}0");
                        inclusive = true;
                        continue;
                    }
                    if !missing {
                        let path = if path.is_empty() {
                            volume.clone()
                        } else if volume.ends_with('/') {
                            format!("{volume}{path}")
                        } else {
                            format!("{prefix}{path}")
                        };
                        rows.push(CatalogTrashRow { id, path, original_path: format!("{prefix}{original_path}") });
                    }
                    if path.is_empty() && !volume.ends_with('/') {
                        break;
                    }
                    cursor.clone_from(&path);
                    inclusive = false;
                    roots.insert(path);
                }
            }
            Ok(rows)
        })
    }

    pub fn list_with(
        &self,
        mut items: Vec<TrashItem>,
        offset: usize,
        limit: usize,
        text: &str,
    ) -> Result<Vec<TrashItem>> {
        let needle = text.trim().to_lowercase();
        let rows = self.catalog_trash_rows()?;
        for row in rows {
            items.push(trash_item(row.id, row.path, row.original_path)?);
        }
        items.retain(|item| item.original_path.to_lowercase().contains(&needle));
        items.sort_by_cached_key(|item| (item.name().to_lowercase(), item.path.clone()));
        Ok(items.into_iter().skip(offset).take(limit).collect())
    }

    pub fn trash_count(&self, query: &str) -> Result<usize> {
        let needle = query.trim().to_lowercase();
        let rows = self.catalog_trash_rows()?;
        Ok(rows.into_iter()
            .filter(|row| needle.is_empty() || row.original_path.to_lowercase().contains(&needle))
            .count())
    }
}

static LOCKS: Lazy<Mutex<HashMap<String, Arc<tokio::sync::Mutex<()>>>>> =
    Lazy::new(|| Mutex::new(HashMap::new()));

/// `std::fs::rename` that refuses to replace an existing destination.
///
/// Android shared storage (sdcardfs/FUSE) rejects `renameat2` with
/// `RENAME_NOREPLACE` with EINVAL, so trash and restore use a plain rename
/// after checking that the destination is free. Callers hold the per-disk
/// trash lock while renaming.
fn rename_no_replace(source: &Path, destination: &Path) -> std::io::Result<()> {
    match std::fs::symlink_metadata(destination) {
        Ok(_) => {
            return Err(std::io::Error::new(
                std::io::ErrorKind::AlreadyExists,
                "trash destination already exists",
            ));
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => return Err(error),
    }
    std::fs::rename(source, destination)
}

fn lock_for_disk(disk: &str) -> Arc<tokio::sync::Mutex<()>> {
    let mut g = LOCKS.lock().expect("trash LOCKS poisoned");
    g.entry(disk.to_string())
        .or_insert_with(|| Arc::new(tokio::sync::Mutex::new(())))
        .clone()
}

fn payload_disk(path: &Path) -> Option<String> {
    path.ancestors()
        .find(|part| part.file_name().is_some_and(|name| name == ".plain-trash"))?
        .parent()?
        .to_str()
        .map(str::to_owned)
}

fn trash_root(disk_mount: &str) -> PathBuf {
    PathBuf::from(disk_mount).join(".plain-trash")
}
fn abs_trash_path(disk: &str, rel: &str) -> PathBuf {
    trash_root(disk).join(rel)
}

fn prepare_trash_parent(disk: &str, relative: &str) -> std::io::Result<()> {
    let root = trash_root(disk);
    let mut builder = std::fs::DirBuilder::new();
    #[cfg(unix)]
    builder.mode(0o700);
    match builder.create(&root) {
        Ok(()) => {}
        Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {}
        Err(error) => return Err(error),
    }
    validate_trash_root(&root)?;
    let mut parent = root;
    for component in Path::new(relative)
        .parent()
        .unwrap_or(Path::new(""))
        .components()
    {
        parent.push(component.as_os_str());
        match std::fs::create_dir(&parent) {
            Ok(()) => {}
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(error) => return Err(error),
        }
        validate_directory(&parent)?;
    }
    Ok(())
}

fn validate_directory(path: &Path) -> std::io::Result<()> {
    if !std::fs::symlink_metadata(path)?.file_type().is_dir() {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "Trash parent must be a real directory",
        ));
    }
    Ok(())
}

fn validate_trash_root(root: &Path) -> std::io::Result<()> {
    let metadata = std::fs::symlink_metadata(root)?;
    if !metadata.file_type().is_dir() {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "Trash root must be a real directory",
        ));
    }
    #[cfg(unix)]
    if metadata.uid() != unsafe { libc::geteuid() } || metadata.mode() & 0o077 != 0 {
        #[cfg(target_os = "android")]
        let synthesized = plain_libs::platform::volumes::linux::has_synthesized_permissions(root)
            .map_err(std::io::Error::other)?;
        #[cfg(not(target_os = "android"))]
        let synthesized = false;
        if !synthesized {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "Trash root must be private and owned by the current user",
            ));
        }
    }
    Ok(())
}

fn writable_disk(
    source: &Path,
    mount: &str,
    mut prepare: impl FnMut(&str) -> std::io::Result<()>,
) -> Result<String> {
    match prepare(mount) {
        Ok(()) => Ok(mount.to_owned()),
        Err(error)
            if matches!(
                error.kind(),
                std::io::ErrorKind::PermissionDenied
                    | std::io::ErrorKind::ReadOnlyFilesystem
                    | std::io::ErrorKind::NotFound
            ) =>
        {
            let parent = source
                .parent()
                .and_then(Path::to_str)
                .ok_or_else(|| anyhow!("trash parent required"))?;
            prepare(parent).with_context(|| {
                format!("cannot prepare writable trash for {}", source.display())
            })?;
            Ok(parent.to_owned())
        }
        Err(error) => Err(error.into()),
    }
}

fn compute_bucket_rel_path(
    kind: &str,
    id: &str,
    original_name: &str,
    when: DateTime<Utc>,
) -> String {
    let prefix = if kind == "dir" { "d" } else { "f" };
    let name = sanitize_bucket_name(original_name);
    format!(
        "data/{:04}/{:02}/{prefix}_{id}_{name}",
        when.year(),
        when.month(),
    )
}

fn sanitize_bucket_name(s: &str) -> String {
    s.chars()
        .filter(|c| {
            c.is_ascii_alphanumeric() || matches!(*c, '.' | '-' | '_' | '+' | ' ' | '(' | ')')
        })
        .collect()
}

fn is_in_plain_trash<P: AsRef<Path>>(p: P) -> bool {
    p.as_ref()
        .components()
        .any(|c| c.as_os_str() == ".plain-trash")
}

pub fn is_trashed_path(p: &str) -> bool {
    is_in_plain_trash(PathBuf::from(p).clean_path())
}

fn validate_trashable_path(p: &Path) -> Result<()> {
    let cleaned = p.clean_path();
    if cleaned.as_os_str().is_empty() || cleaned == PathBuf::from(".") {
        bail!("invalid path");
    }
    if cleaned == PathBuf::from("/") {
        bail!("refuse to trash root");
    }
    if is_in_plain_trash(&cleaned) {
        bail!("refuse to trash items inside .plain-trash");
    }
    Ok(())
}

fn validate_restore_path(p: &Path) -> Result<String> {
    let cleaned = p.clean_path();
    if is_in_plain_trash(&cleaned) {
        let id = parse_trash_id_from_path(&cleaned).ok_or_else(|| anyhow!("invalid trash path"))?;
        Ok(id)
    } else {
        let s = cleaned.to_string_lossy().to_string();
        if s.trim().is_empty() {
            bail!("invalid trash id");
        }
        if s.contains('/') {
            bail!("invalid trash id");
        }
        Ok(s)
    }
}

fn parse_trash_id_from_path(p: &Path) -> Option<String> {
    let name = p.file_name()?.to_str()?;
    let rest = if let Some(s) = name.strip_prefix("f_") {
        s
    } else if let Some(s) = name.strip_prefix("d_") {
        s
    } else {
        return None;
    };
    let id = rest.split('_').next()?;
    if id.is_empty() {
        None
    } else {
        Some(id.to_string())
    }
}

#[cfg(test)]
#[path = "../../../../tests/plain-rs/unit/features/files/trash.rs"]
mod tests;
