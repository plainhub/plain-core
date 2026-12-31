use super::archives::{self, photo_path};
use crate::features::capability::Capability;
use crate::features::enums::DataType;
use crate::runtime::Runtime as CoreRuntime;
use plain_libs::serde_json::{Value, json};
use serde::Deserialize;
use std::{
    collections::{HashMap, HashSet},
    io::{Read, Write},
    path::{Path, PathBuf},
};

const ZIP_SEPARATOR: &str = "!zip!/";
const MAX_ENTRIES: usize = 100_000;

#[derive(Debug)]
pub enum Error {
    Invalid(String),
    Denied(String),
    Missing,
    Failed(String),
    Busy,
}

pub struct Download {
    state: CoreRuntime,
    items: Vec<(PathBuf, String)>,
    staging: Option<Staging>,
    permit: tokio::sync::OwnedSemaphorePermit,
    pub name: String,
}

#[derive(Deserialize, serde::Serialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct ZipFilesRequest {
    r#type: String,
    query: String,
    id: String,
    name: String,
}

fn remote_access_allowed(state: &CoreRuntime) -> bool {
    state.prefs.get_or("remote_access", true)
}

fn decrypt_url_id(state: &CoreRuntime, id: &str) -> Option<String> {
    String::from_utf8(
        crate::features::services::files::links::decrypt(
            state,
            id,
            crate::features::files::resource_link::ResourcePurpose::ZipFiles,
        )
        .ok()?,
    )
    .ok()
}

/// `….zip!zip!/inner` → (archive, inner prefix).
fn split_zip_path(path: &str) -> Option<(PathBuf, String)> {
    let position = path.find(ZIP_SEPARATOR)?;
    let archive = PathBuf::from(&path[..position]);
    let inner = path[position + ZIP_SEPARATOR.len()..].trim_matches('/');
    if !archive.is_file() {
        return None;
    }
    Some((archive, inner.to_owned()))
}

fn check_entry_limit(count: usize) -> Result<(), Error> {
    if count >= MAX_ENTRIES {
        return Err(Error::Invalid(format!("A ZIP download can contain at most {MAX_ENTRIES} files")));
    }
    Ok(())
}

fn walk_directory(
    root: &Path,
    prefix: &str,
    out: &mut Vec<(PathBuf, String)>,
) -> Result<(), Error> {
    let unreadable = |_| Error::Invalid("Failed to read the directory".into());
    let mut pending = vec![root.to_path_buf()];
    while let Some(directory) = pending.pop() {
        for entry in std::fs::read_dir(&directory).map_err(unreadable)? {
            if crate::features::files::tasks::deleting() { return Err(Error::Failed("File task deleted".into())); }
            let entry = entry.map_err(unreadable)?;
            let path = entry.path();
            let name = entry.file_name().to_string_lossy().to_string();
            let relative = path
                .strip_prefix(root)
                .map(|value| value.to_string_lossy().to_string())
                .unwrap_or_else(|_| name.clone());
            let relative = relative.replace('\\', "/");
            let entry_name = if prefix.is_empty() {
                relative
            } else {
                format!("{prefix}/{relative}")
            };
            if path.is_dir() {
                pending.push(path);
            } else {
                check_entry_limit(out.len())?;
                out.push((path, entry_name));
            }
        }
    }
    Ok(())
}

/// Copy the entries under `inner` out of an open archive.
fn collect_archive_entries(
    archive: &Path,
    inner: &str,
    staging: &Staging,
    out: &mut Vec<(PathBuf, String)>,
) -> Result<(), Error> {
    fn unreadable<T>(_: T) -> Error {
        Error::Invalid("Failed to read the archive".into())
    }
    let file = std::fs::File::open(archive).map_err(unreadable)?;
    let mut zip = plain_libs::zip::ZipArchive::new(file).map_err(unreadable)?;
    for index in 0..zip.len() {
        if crate::features::files::tasks::deleting() { return Err(Error::Failed("File task deleted".into())); }
        let mut entry = zip.by_index(index).map_err(unreadable)?;
        if entry.is_dir() {
            continue;
        }
        let name = entry.name().map_err(unreadable)?.into_owned();
        let relative = if inner.is_empty() {
            name.clone()
        } else if let Some(rest) = name.strip_prefix(&format!("{inner}/")) {
            rest.to_owned()
        } else {
            continue;
        };
        if relative.is_empty() || relative.contains("..") {
            continue;
        }
        check_entry_limit(out.len())?;
        let mut target = std::fs::File::create(staging.entry_path(out.len())).map_err(unreadable)?;
        let mut buffer = vec![0; 64 * 1024];
        loop {
            if crate::features::files::tasks::deleting() { return Err(Error::Failed("File task deleted".into())); }
            let read = entry.read(&mut buffer).map_err(unreadable)?;
            if read == 0 {
                break;
            }
            target.write_all(&buffer[..read]).map_err(unreadable)?;
        }
        out.push((staging.entry_path(out.len()), relative));
    }
    Ok(())
}

struct Staging {
    directory: plain_libs::temporary::TempDir,
}

impl Staging {
    fn create(cache: &Path) -> std::io::Result<Self> {
        Ok(Self {
            directory: plain_libs::temporary::Builder::new()
                .prefix("zip-")
                .tempdir_in(cache)?,
        })
    }

    fn entry_path(&self, index: usize) -> PathBuf {
        self.directory.path().join(format!("{index}.entry"))
    }
}

impl Download {
    pub fn into_stream(self) -> impl futures_util::Stream<Item = Result<bytes::Bytes, String>> {
        archives::stream(self.state, self.items, self.staging, self.permit)
    }
}

fn prepare_download(
    state: &CoreRuntime,
    items: Vec<(PathBuf, String)>,
    name: String,
    staging: Option<Staging>,
    permit: tokio::sync::OwnedSemaphorePermit,
) -> Result<Download, Error> {
    for (path, _) in items.iter().filter(|_| staging.is_none()) {
        crate::features::services::files::links::authorize_path(state, &path.to_string_lossy())
            .map_err(|error| Error::Denied(error.to_string()))?;
    }
    let items =
        archives::validate_items(items).map_err(|error| Error::Invalid(error.to_string()))?;
    Ok(Download {
        state: state.clone(),
        items,
        staging,
        permit,
        name,
    })
}
pub async fn directory(state: &CoreRuntime, id: &str) -> Result<Download, Error> {
    let permit = state.archives.acquire().ok_or(Error::Busy)?;
    if id.is_empty() {
        return Err(Error::Invalid("".into()));
    }
    // Share links stay reachable without desktop access, exactly like before.
    if let Ok((crate::features::files::resource_link::Scope::Share(sid), _)) =
        crate::features::files::resource_link::parse(id)
    {
        let shares =
            crate::features::files::shares::Service::new(state.db.clone(), state.prefs.clone());
        let path = match shares.resolve_file(&sid, id) {
            Ok(Some(path)) => PathBuf::from(path),
            _ => return Err(Error::Denied("".into())),
        };
        let entries = match shares.archive(&sid, id) {
            Ok(entries) => entries,
            Err(error) => return Err(Error::Invalid(error.to_string())),
        };
        let items: Vec<(PathBuf, String)> = entries
            .into_iter()
            .map(|entry| (PathBuf::from(entry.real_path), entry.virtual_path))
            .collect();
        let name = format!(
            "{}.zip",
            path.file_name()
                .map(|value| value.to_string_lossy().to_string())
                .unwrap_or_default()
        );
        return prepare_download(state, items, name, None, permit);
    }
    if !remote_access_allowed(state) {
        return Err(Error::Denied("".into()));
    }
    use crate::features::services::files::links;
    let file = match links::resolve(state, id, super::content::Action::Download, None).await {
        Ok(file) => file,
        Err(error) => return Err(Error::Denied(error.to_string())),
    };
    directory_at(state, file.path, file.name, permit, false)
}

pub(crate) async fn prepare_directory_task(
    state: &CoreRuntime,
    path: String,
    task_id: String,
    permit: tokio::sync::OwnedSemaphorePermit,
) -> plain_libs::anyhow::Result<super::archives::TaskArchive> {
    let prepare = || {
        let path = super::references::resolve(state.db.clone(), state.directory.clone(), &path)
            .map_err(|error| Error::Denied(error.to_string()))?;
        if !Path::new(&path).is_absolute() {
            return Err(Error::Invalid("Absolute directory path required".into()));
        }
        super::links::authorize_path(state, &path)
            .map_err(|error| Error::Denied(error.to_string()))?;
        directory_at(state, path, String::new(), permit, true)
    };
    let download = prepare().map_err(|error| {
        let message = match error {
            Error::Invalid(message) | Error::Denied(message) | Error::Failed(message) => message,
            Error::Missing => "Directory not found".into(),
            Error::Busy => unreachable!("task holds an archive permit"),
        };
        plain_libs::anyhow::anyhow!(message)
    })?;
    let cancel = super::archive_operations::Cancel(Default::default());
    let canceled = cancel.0.clone();
    crate::features::files::tasks::archive_worker(move || {
        let Download {
            state,
            items,
            staging: _staging,
            permit: _permit,
            name,
        } = download;
        archives::build_task(&state, items, task_id, name, &canceled)
    })
    .await?
}

fn directory_at(
    state: &CoreRuntime,
    path: String,
    json_name: String,
    permit: tokio::sync::OwnedSemaphorePermit,
    task_download: bool,
) -> Result<Download, Error> {
    if path.is_empty() {
        return Err(Error::Invalid("".into()));
    }
    if let Some((archive, inner)) = split_zip_path(&path) {
        let task_cache;
        let cache = if task_download {
            task_cache = super::archives::task_download_root(state.cache.root());
            std::fs::create_dir_all(&task_cache)
                .map_err(|_| Error::Failed("Failed to stage the archive".into()))?;
            &task_cache
        } else {
            state.cache.root()
        };
        let staging = match Staging::create(cache) {
            Ok(staging) => staging,
            Err(_) => {
                return Err(Error::Failed("Failed to stage the archive".into()));
            }
        };
        let mut items = Vec::new();
        collect_archive_entries(&archive, &inner, &staging, &mut items)?;
        let folder = if inner.is_empty() {
            archive
                .file_name()
                .map(|value| value.to_string_lossy().to_string())
                .unwrap_or_default()
        } else {
            inner.rsplit('/').next().unwrap_or_default().to_owned()
        };
        let name = if json_name.is_empty() {
            format!("{folder}.zip")
        } else {
            json_name
        };
        return prepare_download(state, items, name, Some(staging), permit);
    }
    let root = PathBuf::from(&path);
    if !root.is_dir() {
        return Err(Error::Missing);
    }
    let mut items = Vec::new();
    walk_directory(&root, "", &mut items)?;
    let folder = root
        .file_name()
        .map(|value| value.to_string_lossy().to_string())
        .unwrap_or_default();
    let name = if json_name.is_empty() {
        format!("{folder}.zip")
    } else {
        json_name
    };
    prepare_download(state, items, name, None, permit)
}

/// Resolve attachment paths against the shared data root.
fn stored_path(directory: &Path, stored: &str) -> PathBuf {
    let path = Path::new(stored);
    if stored.is_empty() || path.is_absolute() {
        path.to_path_buf()
    } else {
        directory.join(path)
    }
}

fn app_file_entries(
    db: &crate::infrastructure::db::Db, directory: &Path,
    query: &str,
) -> plain_libs::anyhow::Result<Vec<(PathBuf, String)>> {
    let files = match query.strip_prefix("ids:") {
        Some(ids) => db.app_files_by_ids(&ids.split(',').filter(|id|!id.is_empty())
            .map(|id|id.split('.').next().unwrap_or_default()).collect::<Vec<_>>())?,
        None => db.app_file_items(0, i32::MAX, query)?,
    };
    let names = db.attachment_names(&files)?;
    Ok(files
        .into_iter()
        .map(|file| {
            let entry_name =
                crate::features::chat::attachments::app_file_store::display_name(&file, &names);
            (stored_path(directory, &file.real_path), entry_name)
        })
        .collect())
}

async fn media_entries(
    state: &CoreRuntime,
    kind: DataType,
    query: &str,
) -> plain_libs::anyhow::Result<Vec<(PathBuf, String)>> {
    let rows = crate::features::services::files::catalog::MediaCatalog::new(
        state.db.clone(),
        state.host.clone(),
        state.prefs.clone(),
    )
    .rows(
        kind,
        query,
        crate::features::prefs::settings::MediaSortBy::UpdatedAtDesc,
        i32::MAX as u32,
        0,
    )
    .await
    .map_err(plain_libs::anyhow::Error::msg)?;
    let mut items = Vec::with_capacity(rows.len());
    for row in rows {
        let Some(path) = row["path"].as_str() else {
            continue;
        };
        if path.starts_with("ph://") {
            let id = row["id"]
                .as_str()
                .ok_or_else(|| plain_libs::anyhow::anyhow!("PhotoKit media ID is missing"))?;
            let file = state.file_platform.resource_media_file(id).await?;
            plain_libs::anyhow::ensure!(file.path == path, "PhotoKit selection changed");
            plain_libs::anyhow::ensure!(!file.name.is_empty(), "PhotoKit filename is missing");
            items.push((PathBuf::from(file.path), file.name));
        } else {
            items.push((PathBuf::from(path), String::new()));
        }
    }
    Ok(items)
}

/// Media archives are flat. Reserve original names up front so a generated
/// suffix cannot take the name of a later photo.
fn assign_media_entry_names(items: &mut [(PathBuf, String)]) -> plain_libs::anyhow::Result<()> {
    for (path, name) in items.iter_mut().filter(|(_, name)| name.is_empty()) {
        *name = path
            .file_name()
            .and_then(|name| name.to_str())
            .ok_or_else(|| plain_libs::anyhow::anyhow!("Invalid archive entry name"))?
            .to_owned();
    }
    let mut occupied: HashSet<_> = items.iter().map(|(_, name)| name.clone()).collect();
    let mut next_suffix = HashMap::<String, usize>::new();
    for (_, name) in items {
        let next = next_suffix.entry(name.clone()).or_default();
        if *next == 0 {
            *next = 1;
            continue;
        }
        let (stem, extension) = match name.rfind('.') {
            Some(index) if index > 0 => name.split_at(index),
            _ => (name.as_str(), ""),
        };
        loop {
            let candidate = format!("{stem} ({next}){extension}");
            *next += 1;
            if occupied.insert(candidate.clone()) {
                *name = candidate;
                break;
            }
        }
    }
    Ok(())
}

async fn package_entries(
    state: &CoreRuntime,
    query: &str,
) -> plain_libs::anyhow::Result<Vec<(PathBuf, String)>> {
    crate::features::services::capabilities::require(&state.host, Capability::Packages).await?;
    let facts = state
        .host
        .call("systemPackageFacts", json!({}))
        .await
        .map_err(plain_libs::anyhow::Error::msg)?;
    let facts: Vec<Value> = plain_libs::serde_json::from_value(facts)?;
    let items =
        crate::features::services::packages::query::packages(&state.db, facts, query, "NAME_ASC")?;
    Ok(items
        .iter()
        .filter_map(|item| {
            // "<AppName>-<package>-<version>.apk", matching the web client's app downloads.
            let clean = |value: &str| {
                value
                    .chars()
                    .filter(|c| {
                        !(c.is_whitespace()
                            || c.is_control()
                            || matches!(c, '/' | '\\' | '?' | '*' | ':' | '"' | '<' | '>' | '|'))
                    })
                    .collect::<String>()
            };
            let name = [
                clean(item["name"].as_str().unwrap_or_default()),
                clean(item["id"].as_str().unwrap_or_default()),
                clean(item["version"].as_str().unwrap_or_default()),
            ]
            .into_iter()
            .filter(|part| !part.is_empty())
            .collect::<Vec<_>>()
            .join("-");
            Some((
                PathBuf::from(item["path"].as_str()?),
                format!("{name}.apk"),
            ))
        })
        .collect())
}

#[derive(Deserialize)]
struct DownloadFileItem {
    path: String,
    #[serde(default)]
    name: String,
}

/// Consumes the selection `setTempValue` parked under `key`.
fn temp_file_entries(state: &CoreRuntime, key: &str) -> Vec<(PathBuf, String)> {
    let Some(value) = state.temp_values.take(key) else {
        return Vec::new();
    };
    plain_libs::serde_json::from_str::<Vec<DownloadFileItem>>(&value)
        .map(|items| {
            items
                .into_iter()
                .map(|item| (PathBuf::from(item.path), item.name))
                .collect()
        })
        .unwrap_or_default()
}

async fn zip_items(
    state: &CoreRuntime,
    request: &ZipFilesRequest,
) -> plain_libs::anyhow::Result<Vec<(PathBuf, String)>> {
    let data_type: DataType =
        plain_libs::serde_json::from_value(Value::String(request.r#type.clone()))?;
    let is_media = data_type.media_type_str().is_some();
    let mut items = match data_type {
        kind if is_media => media_entries(state, kind, &request.query).await,
        DataType::AppFile => app_file_entries(&state.db,&state.directory,&request.query),
        DataType::Package => package_entries(state, &request.query).await,
        DataType::File => Ok(temp_file_entries(state, &request.id)),
        _ => plain_libs::anyhow::bail!("unsupported archive type"),
    }?;
    items.retain(|(path, _)| match photo_path(path) {
        Some(_) => is_media,
        None => path.is_file(),
    });
    if is_media {
        assign_media_entry_names(&mut items)?;
    }
    Ok(items)
}

pub async fn files(state: &CoreRuntime, id: &str) -> Result<Download, Error> {
    let permit = state.archives.acquire().ok_or(Error::Busy)?;
    if !remote_access_allowed(state) {
        return Err(Error::Denied("".into()));
    }
    let Some(plaintext) = decrypt_url_id(state, id) else {
        return Err(Error::Invalid("File is expired or does not exist.".into()));
    };
    let request: ZipFilesRequest = match plain_libs::serde_json::from_str(&plaintext) {
        Ok(request) => request,
        Err(error) => return Err(Error::Invalid(error.to_string())),
    };
    if request.r#type.is_empty() {
        return Err(Error::Invalid("".into()));
    }
    // The host answers only the platform lookups it owns; attachment rows and
    // the parked selection are already in this process.
    let items: Vec<(PathBuf, String)> = match zip_items(state, &request).await {
        Ok(items) => items,
        Err(error) => return Err(Error::Invalid(error.to_string())),
    };
    if items.is_empty() {
        return Err(Error::Missing);
    }
    let name = if request.name.is_empty() {
        "download.zip".to_owned()
    } else {
        request.name
    };
    prepare_download(state, items, name, None, permit)
}

#[cfg(test)]
#[path = "../../../../../tests/plain-rs/unit/features/services/files/archive_downloads.rs"]
mod tests;
