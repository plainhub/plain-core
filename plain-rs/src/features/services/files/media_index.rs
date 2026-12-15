use crate::features::enums::DataType;
use crate::features::files::index_scope::Scope;
use crate::features::media::catalog_paths;
use crate::infrastructure::db::MediaFileMetadataRead;
use std::path::Path;

pub struct FileReads {
    pub media: Vec<MediaFileMetadataRead>,
    pub generic: Vec<String>,
}

pub(super) fn accepts(
    path: &Path,
    scope: Option<&Scope>,
    directory: &Path,
    cache: &Path,
    excluded_roots: &[String],
) -> bool {
    if catalog_paths::scan_excluded_root(path).is_some() {
        return false;
    }
    match scope {
        Some(scope) => scope.contains(path),
        None => !catalog_paths::is_file_excluded_at(
            &path.to_string_lossy(),
            directory,
            cache,
            excluded_roots,
        ),
    }
}

pub(super) fn data_type(
    path: &str,
    directory: &Path,
    cache: &Path,
    excluded_roots: &[String],
) -> DataType {
    if catalog_paths::is_media_excluded_at(path, directory, cache, excluded_roots) {
        return DataType::File;
    }
    let kind = catalog_paths::infer_type(path);
    [
        DataType::Audio,
        DataType::Video,
        DataType::Image,
        DataType::Doc,
    ]
    .into_iter()
    .find(|data_type| data_type.media_type_str() == Some(kind))
    .unwrap_or(DataType::File)
}

pub fn read_files(
    directory: &Path,
    cache: &Path,
    excluded_roots: &[String],
    paths: Vec<String>,
    scope: Option<&Scope>,
) -> Result<FileReads, String> {
    for path in &paths {
        crate::features::services::files::platform::authorize_native(Path::new(path), false)
            .map_err(|error| error.to_string())?;
    }
    let directory = directory
        .canonicalize()
        .map_err(|error| error.to_string())?;
    let mut files = FileReads {
        media: Vec::new(),
        generic: Vec::new(),
    };
    for path in paths {
        let path = Path::new(&path)
            .canonicalize()
            .map_err(|error| error.to_string())?;
        let metadata = path.metadata().map_err(|error| error.to_string())?;
        if !metadata.is_dir() && !metadata.is_file() {
            return Err("Regular completed file required".into());
        }
        let name = path
            .to_str()
            .ok_or("Invalid completed file path encoding")?;
        if !accepts(&path, scope, &directory, cache, excluded_roots) {
            continue;
        }
        let data_type = if metadata.is_file() {
            data_type(name, &directory, cache, excluded_roots)
        } else {
            DataType::File
        };
        if data_type == DataType::File {
            files.generic.push(name.to_owned());
            continue;
        }
        let read = crate::features::media::file_metadata::read(
            &path,
            data_type,
            plain_libs::media::image_io::file_dimensions,
        )
        .map_err(|error| error.to_string())?;
        files.media.push(read);
    }
    Ok(files)
}

pub fn record_generic(
    db: &crate::infrastructure::db::Db,
    paths: &[String],
) -> Result<Vec<i32>, String> {
    if paths.is_empty() {
        return Ok(Vec::new());
    }
    let mut types: Vec<_> = db
        .with_conn(|conn| crate::infrastructure::db::files::catalog_at_paths(conn, paths))
        .map_err(|error| error.to_string())?
        .into_iter()
        .filter(|row| !row.missing)
        .map(|row| row.data_type)
        .collect();
    types.sort_unstable();
    types.dedup();
    let rows = db
        .record_file_paths(paths, Some(crate::infrastructure::db::FileKind::File))
        .map_err(|error| error.to_string())?;
    types.extend(rows.into_iter().map(|row| row.kind.data_type().kind()));
    Ok(types)
}
