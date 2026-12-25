use super::paths::{component_eq, normalized, under};

#[derive(Clone)]
pub struct Defaults {
    pub excluded_directories: Vec<String>,
    pub excluded_names: Vec<String>,
}

pub fn defaults() -> Defaults {
    static DEFAULTS: std::sync::OnceLock<Defaults> = std::sync::OnceLock::new();
    DEFAULTS.get_or_init(resolve_defaults).clone()
}

impl Default for Defaults {
    fn default() -> Self {
        defaults()
    }
}

pub(super) fn resolve_defaults() -> Defaults {
    let mut excluded_directories = super::platform::index_directories();
    excluded_directories.push(normalized(&std::env::temp_dir()));
    excluded_directories.sort();
    excluded_directories.dedup();
    Defaults {
        excluded_directories,
        excluded_names: [
            ".cache",
            ".config",
            ".local",
            ".git",
            "node_modules",
            "target",
            "build",
            "dist",
            "out",
            ".plain-trash",
            "lost+found",
            "$Recycle.Bin",
            "System Volume Information",
        ]
        .map(str::to_owned)
        .to_vec(),
    }
}

impl Defaults {
    pub(super) fn excluded(&self, path: &str, is_dir: impl FnOnce() -> bool) -> bool {
        let excluded = |part: &str| {
            part.starts_with('.')
                || self
                    .excluded_names
                    .iter()
                    .any(|name| component_eq(part, name))
        };
        let (parent, name) = path.rsplit_once('/').unwrap_or(("", path));
        super::platform::excluded_profile_directory(path)
            || self
                .excluded_directories
                .iter()
                .any(|root| under(path, root) && !(root == "/run" && super::platform::flatpak_media_directory(path)))
            || parent.split('/').any(excluded)
            || (excluded(name) && is_dir())
    }
}
