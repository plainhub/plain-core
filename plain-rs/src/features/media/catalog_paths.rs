#[cfg(test)]
use crate::features::files::index_scope::platform::under_root_case_insensitive;
use crate::features::files::index_scope::platform::{
    media_package_component as is_excluded_package_component,
    media_private_directory as is_platform_private_root, media_system_directory as is_system_root,
    under_root,
};
use std::path::Path;

const EXCLUDED_DIR_NAMES: &[&str] = &["node_modules"];

const PROFILE_CACHE_NAMES: &[&str] = &["cache", "caches", "gpucache", "code cache", "cachestorage"];

#[cfg(target_os = "macos")]
pub fn requires_foreground_scan(path: &Path) -> bool {
    let mut components = path.components();
    if components
        .next()
        .is_some_and(|part| part.as_os_str() == "/")
        && components
            .next()
            .is_some_and(|part| part.as_os_str().eq_ignore_ascii_case("Users"))
        && components.next().is_some()
        && let Some(directory) = components.next()
    {
        let directory = directory.as_os_str();
        if ["Desktop", "Documents", "Downloads", "Music"]
            .iter()
            .any(|name| directory.eq_ignore_ascii_case(name))
            || (directory.eq_ignore_ascii_case("Library")
                && components
                    .next()
                    .is_some_and(|part| part.as_os_str().eq_ignore_ascii_case("Mobile Documents")))
            || (directory.eq_ignore_ascii_case("Pictures")
                && components.next().is_some_and(|part| {
                    part.as_os_str().eq_ignore_ascii_case("Photo Booth Library")
                }))
        {
            return true;
        }
    }
    path.ancestors()
        .filter_map(Path::extension)
        .any(|extension| {
            ["musiclibrary", "photoslibrary", "imovielibrary"]
                .iter()
                .any(|name| extension.eq_ignore_ascii_case(name))
        })
}

#[cfg(not(target_os = "macos"))]
pub fn requires_foreground_scan(_path: &Path) -> bool {
    false
}

fn volume_ancestors(path: &Path) -> impl Iterator<Item = &Path> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        let mut device = None;
        path.ancestors().take_while(move |ancestor| {
            if let Ok(metadata) = std::fs::metadata(ancestor) {
                let current = metadata.dev();
                if device.is_some_and(|device| device != current) {
                    return false;
                }
                device = Some(current);
            }
            true
        })
    }
    #[cfg(not(unix))]
    {
        path.ancestors()
    }
}

pub fn scan_excluded_root(path: &Path) -> Option<&Path> {
    volume_ancestors(path)
        .find(|ancestor| {
            ancestor
                .file_name()
                .is_some_and(|name| name.to_string_lossy().starts_with('.'))
                || hidden_ancestor_excluded(
                    &path.to_string_lossy(),
                    ancestor,
                    is_native_hidden(ancestor),
                )
        })
        .or_else(|| git_project_root(path))
}

pub fn git_project_root(path: &Path) -> Option<&Path> {
    let directory = if path.is_dir() {
        Some(path)
    } else {
        path.parent()
    }?;
    volume_ancestors(directory).find(|directory| {
        std::fs::metadata(directory.join(".git"))
            .is_ok_and(|metadata| metadata.is_dir() || metadata.is_file())
            || (directory.join("HEAD").is_file()
                && directory.join("objects").is_dir()
                && (directory.join("refs").is_dir() || directory.join("packed-refs").is_file()))
    })
}

pub fn is_file_excluded_at(
    path: &str,
    data_dir: &Path,
    cache_dir: &Path,
    extra_roots: &[String],
) -> bool {
    let mut exclusions = extra_roots.to_vec();
    exclusions.extend([data_dir, cache_dir].map(crate::features::files::index_scope::normalized));
    crate::features::files::index_scope::Scope {
        directories: Vec::new(),
        volumes: Vec::new(),
        exclusions,
        defaults: crate::features::files::index_scope::defaults(),
    }
    .excluded(path)
}

pub fn is_media_excluded_at(
    path: &str,
    data_dir: &Path,
    cache_dir: &Path,
    extra_roots: &[String],
) -> bool {
    let p = plain_libs::utils::file_path::index_text(path);
    if is_media_excluded_name_or_root(&p, data_dir, cache_dir, extra_roots) {
        return true;
    }
    volume_ancestors(Path::new(path)).any(|dir| {
        dir.join(".nomedia").is_file() || hidden_ancestor_excluded(&p, dir, is_native_hidden(dir))
    })
}

fn hidden_ancestor_excluded(path: &str, ancestor: &Path, hidden: bool) -> bool {
    hidden && !is_cloud_drive_ancestor(path, ancestor)
}

#[cfg(target_os = "macos")]
fn is_cloud_drive_ancestor(path: &str, ancestor: &Path) -> bool {
    if let Some(cloud) = crate::features::files::index_scope::macos_cloud_documents_root(path) {
        cloud.starts_with(ancestor)
    } else {
        crate::features::files::index_scope::macos_cloud_documents_ancestor(path)
            && Path::new(path).starts_with(ancestor)
    }
}

#[cfg(not(target_os = "macos"))]
fn is_cloud_drive_ancestor(_path: &str, _ancestor: &Path) -> bool {
    false
}

pub fn is_media_excluded_name_or_root(
    p: &str,
    data_dir: &Path,
    cache_dir: &Path,
    extra_roots: &[String],
) -> bool {
    let mut follows_user_data = false;
    if Path::new(&p).components().any(|c| {
        c.as_os_str().to_str().is_some_and(|comp| {
            let profile_cache = follows_user_data
                && PROFILE_CACHE_NAMES
                    .iter()
                    .any(|name| comp.eq_ignore_ascii_case(name));
            follows_user_data = comp.eq_ignore_ascii_case("User Data");
            comp.starts_with('.')
                || EXCLUDED_DIR_NAMES
                    .iter()
                    .any(|name| comp.eq_ignore_ascii_case(name))
                || is_excluded_package_component(comp)
                || profile_cache
        })
    }) {
        return true;
    }
    if is_system_root(p) {
        return true;
    }
    if is_platform_private_root(p) {
        return true;
    }
    for root in extra_roots {
        if under_root(&p, plain_libs::utils::file_path::index_text(root).trim_end_matches('/')) {
            return true;
        }
    }
    for dir in [data_dir, cache_dir] {
        let s = plain_libs::utils::file_path::index_text(&dir.to_string_lossy());
        if under_root(&p, s.trim_end_matches('/')) {
            return true;
        }
    }
    false
}

#[cfg(target_os = "windows")]
pub fn is_native_hidden(path: &Path) -> bool {
    use std::os::windows::fs::MetadataExt;
    std::fs::symlink_metadata(path).is_ok_and(|meta| meta.file_attributes() & (0x2 | 0x4) != 0)
}

#[cfg(target_os = "macos")]
pub fn is_native_hidden(path: &Path) -> bool {
    use std::os::macos::fs::MetadataExt;
    std::fs::symlink_metadata(path).is_ok_and(|meta| meta.st_flags() & 0x8000 != 0)
}

#[cfg(not(any(target_os = "windows", target_os = "macos")))]
pub fn is_native_hidden(_path: &Path) -> bool {
    false
}

pub fn infer_type(name: &str) -> &'static str {
    let mime = plain_libs::utils::mime::mime_from_ext(name);
    if mime.starts_with("image/") {
        "image"
    } else if mime == "video/mp2t" {
        let path = Path::new(name);
        if path.is_file()
            && std::fs::File::open(path)
                .ok()
                .and_then(plain_libs::media::transport_stream_layout)
                .is_some()
        {
            "video"
        } else {
            "other"
        }
    } else if mime.starts_with("video/") {
        "video"
    } else if mime.starts_with("audio/") {
        "audio"
    } else if DOC_EXTENSIONS.iter().any(|extension| {
        name.rsplit('.')
            .next()
            .is_some_and(|value| value.eq_ignore_ascii_case(extension))
    }) {
        "doc"
    } else {
        "other"
    }
}

const DOC_EXTENSIONS: &[&str] = &[
    "pdf", "doc", "docx", "xls", "xlsx", "ppt", "pptx", "odt", "ods", "odp", "rtf", "txt", "md",
    "csv", "epub",
];

pub fn selected_roots(root: String, source_dirs: &[String]) -> Vec<std::path::PathBuf> {
    if root == "/" {
        let sources = source_dirs
            .iter()
            .filter(|dir| !dir.is_empty())
            .map(std::path::PathBuf::from)
            .collect::<Vec<_>>();
        return sources;
    }
    vec![std::path::PathBuf::from(root)]
}

#[cfg(test)]
#[path = "../../../../tests/plain-rs/unit/features/media/catalog_paths.rs"]
mod tests;
