use std::fs;
use std::path::{Path, PathBuf};

use crate::anyhow::{Context, Result};

pub fn walk_files(
    root: &Path,
    excluded: impl FnMut(&Path) -> bool,
    canceled: impl FnMut() -> bool,
    visit: impl FnMut(&Path) -> Result<()>,
) -> Result<()> {
    walk(root, excluded, canceled, visit, false, |_| {})
}

pub fn walk_entries(
    root: &Path,
    excluded: impl FnMut(&Path) -> bool,
    canceled: impl FnMut() -> bool,
    visit: impl FnMut(&Path) -> Result<()>,
) -> Result<()> {
    walk_entries_with_skipped(root, excluded, canceled, visit, |_| {})
}

pub fn walk_entries_with_skipped(
    root: &Path,
    excluded: impl FnMut(&Path) -> bool,
    canceled: impl FnMut() -> bool,
    visit: impl FnMut(&Path) -> Result<()>,
    skipped: impl FnMut(&Path),
) -> Result<()> {
    walk(root, excluded, canceled, visit, true, skipped)
}

fn walk(
    root: &Path,
    mut excluded: impl FnMut(&Path) -> bool,
    mut canceled: impl FnMut() -> bool,
    mut visit: impl FnMut(&Path) -> Result<()>,
    include_directories: bool,
    mut skipped: impl FnMut(&Path),
) -> Result<()> {
    if !root.is_absolute() {
        return Err(crate::anyhow::anyhow!(
            "file walk root is not an absolute path: {}",
            root.display()
        ));
    }
    if canceled() {
        return Err(canceled_error(root));
    }
    let root_meta = match fs::symlink_metadata(root) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == std::io::ErrorKind::PermissionDenied => {
            skipped(root);
            return Ok(());
        }
        Err(error) => {
            return Err(error)
                .with_context(|| format!("cannot read file walk root {}", root.display()));
        }
    };
    if root_meta.file_type().is_symlink() {
        return Err(crate::anyhow::anyhow!(
            "file walk root is a symlink and is not followed: {}",
            root.display()
        ));
    }
    if !root_meta.is_file() && !root_meta.is_dir() {
        return Err(crate::anyhow::anyhow!(
            "file walk root is neither a regular file nor a directory: {}",
            root.display()
        ));
    }
    if excluded(root) {
        return Ok(());
    }
    if root_meta.is_file() {
        if canceled() {
            return Err(canceled_error(root));
        }
        visit(root).with_context(|| format!("cannot visit {}", root.display()))?;
        return Ok(());
    }

    let mut stack: Vec<PathBuf> = vec![root.to_path_buf()];
    while let Some(directory) = stack.pop() {
        if canceled() {
            return Err(canceled_error(root));
        }
        let entries = match fs::read_dir(&directory) {
            Ok(entries) => entries,
            Err(error)
                if include_directories
                    && directory != root
                    && error.kind() == std::io::ErrorKind::NotFound
                    && root.is_dir() =>
            {
                continue;
            }
            Err(error) if error.kind() == std::io::ErrorKind::PermissionDenied => {
                skipped(&directory);
                continue;
            }
            Err(error) => {
                return Err(error)
                    .with_context(|| format!("cannot read directory {}", directory.display()));
            }
        };
        if include_directories {
            visit(&directory).with_context(|| format!("cannot visit {}", directory.display()))?;
        }
        let mut subdirectories = Vec::new();
        for entry in entries {
            let entry = match entry {
                Ok(entry) => entry,
                Err(error) if error.kind() == std::io::ErrorKind::PermissionDenied => {
                    skipped(&directory);
                    continue;
                }
                Err(error) => {
                    return Err(error).with_context(|| {
                        format!("cannot read an entry of {}", directory.display())
                    });
                }
            };
            if canceled() {
                return Err(canceled_error(root));
            }
            let path = entry.path();
            if excluded(&path) {
                continue;
            }
            let file_type = match entry.file_type() {
                Ok(kind) => kind,
                Err(error) if error.kind() == std::io::ErrorKind::PermissionDenied => {
                    skipped(&path);
                    continue;
                }
                Err(error) => {
                    return Err(error).with_context(|| {
                        format!("cannot read the file type of {}", path.display())
                    });
                }
            };
            if file_type.is_dir() {
                subdirectories.push(path);
            } else if file_type.is_file() {
                if canceled() {
                    return Err(canceled_error(root));
                }
                visit(&path).with_context(|| format!("cannot visit {}", path.display()))?;
            }
        }
        stack.extend(subdirectories.into_iter().rev());
    }
    Ok(())
}

fn canceled_error(root: &Path) -> crate::anyhow::Error {
    crate::anyhow::Error::new(std::io::Error::new(
        std::io::ErrorKind::Interrupted,
        format!("file walk canceled: {}", root.display()),
    ))
}

#[cfg(test)]
#[path = "../../tests/plain-libs/unit/file_walk.rs"]
mod tests;
