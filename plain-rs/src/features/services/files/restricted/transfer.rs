use super::*;
use crate::features::files::tasks::{self, FileTaskType};
use std::path::PathBuf;
use tokio::fs;

fn name(path: &Path) -> Result<&str> {
    path.file_name()
        .and_then(|s| s.to_str())
        .ok_or_else(|| anyhow!("File name required"))
}

fn text(path: &Path) -> Result<&str> {
    path.to_str().ok_or_else(|| anyhow!("Invalid file path"))
}

impl RestrictedFiles {
    async fn children(&self, path: &Path) -> Result<Option<Vec<PathBuf>>> {
        let value = text(path)?;
        if root(value).is_some() {
            if !self
                .stat(value)
                .await?
                .ok_or_else(|| anyhow!("Source not found"))?
                .is_dir
            {
                return Ok(None);
            }
            return Ok(Some(
                self.list(value, None)
                    .await?
                    .into_iter()
                    .map(|e| e.path.into())
                    .collect(),
            ));
        }
        let meta = fs::symlink_metadata(path).await?;
        ensure!(
            meta.is_file() || meta.is_dir(),
            "Regular file or directory required"
        );
        if meta.is_file() {
            return Ok(None);
        }
        let mut entries = fs::read_dir(path).await?;
        let mut children = Vec::new();
        while let Some(entry) = entries.next_entry().await? {
            children.push(entry.path());
        }
        Ok(Some(children))
    }

    async fn authorize_tree(&self, path: &str, write: bool) -> Result<()> {
        if root(path).is_none() {
            self.0.protect_tree(path, write).await?;
            self.0.authorize(path, write).await?;
        } else if write {
            ensure!(
                root(path) != Some(path.trim_end_matches('/')),
                "Cannot change system folder root"
            );
        }
        Ok(())
    }

    async fn copy_item(&self, source: &str, target: &str, overwrite: bool) -> Result<()> {
        let mut input = if root(source).is_some() {
            self.open(source, Command::Read).await?
        } else {
            fs::File::open(source).await?
        };
        let size = input.metadata().await?.len();
        let mut output = if root(target).is_some() {
            self.open(
                target,
                if overwrite {
                    Command::Write
                } else {
                    Command::Create
                },
            )
            .await?
        } else {
            fs::OpenOptions::new()
                .write(true)
                .create(true)
                .create_new(!overwrite)
                .truncate(overwrite)
                .open(target)
                .await?
        };
        let copied = tokio::io::copy(&mut input, &mut output).await?;
        output.flush().await?;
        output.sync_all().await?;
        ensure!(size == copied, "Source changed during copy");
        Ok(())
    }

    pub async fn copy(&self, source: &str, target: &str, overwrite: bool) -> Result<()> {
        self.authorize_tree(source, false).await?;
        self.authorize_tree(target, true).await?;
        ensure!(!Path::new(target).starts_with(source), "Cannot copy into source");
        let mut pending = vec![(PathBuf::from(source), PathBuf::from(target))];
        while let Some((src, dst)) = pending.pop() {
            ensure!(!tasks::deleting(), "File task deleted");
            let destination = text(&dst)?;
            if root(destination).is_none() {
                self.0.authorize(destination, true).await?;
                if let Ok(meta) = fs::symlink_metadata(&dst).await {
                    ensure!(!meta.is_symlink(), "Invalid destination");
                }
            }
            if let Some(children) = self.children(&src).await? {
                if root(destination).is_some() {
                    self.call::<()>(Command::Mkdir, destination).await?;
                } else {
                    fs::create_dir_all(&dst).await?;
                }
                for child in children {
                    let target = dst.join(name(&child)?);
                    pending.push((child, target));
                }
            } else {
                self.copy_item(text(&src)?, destination, overwrite).await?;
            }
        }
        self.0.invalidate_mount_size(Path::new(target));
        if root(target).is_none() {
            self.0.scan(&[target.to_owned()]).await?;
        }
        Ok(())
    }

    async fn remove(&self, path: &str) -> Result<()> {
        self.authorize_tree(path, true).await?;
        ensure!(root(path).is_some(), "System folder required");
        let mut pending = vec![(PathBuf::from(path), false)];
        while let Some((item, visited)) = pending.pop() {
            ensure!(!tasks::deleting(), "File task deleted");
            if !visited && let Some(children) = self.children(&item).await? {
                pending.push((item, true));
                pending.extend(children.into_iter().map(|p| (p, false)));
                continue;
            }
            self.call::<()>(Command::Delete, text(&item)?).await?;
        }
        self.0.invalidate_mount_size(Path::new(path));
        Ok(())
    }

    pub async fn delete(&self, paths: Vec<String>, done: &mut Vec<String>) -> Result<usize> {
        for path in paths {
            self.remove(&path).await?;
            done.push(path);
        }
        Ok(done.len())
    }

    pub async fn transfer(
        &self,
        tasks: &super::super::file_tasks::FileTasks,
        kind: FileTaskType,
        paths: Vec<String>,
        directory: &str,
        overwrite: bool,
        done: &mut Vec<String>,
    ) -> Result<()> {
        for source in paths {
            ensure!(!tasks::deleting(), "File task deleted");
            let target = Path::new(directory).join(name(Path::new(&source))?);
            let dst = text(&target)?;
            if kind == FileTaskType::Move
                && !overwrite
                && root(&source).is_some()
                && root(&source) == root(dst)
            {
                self.call::<()>(Command::Rename { destination: dst }, &source)
                    .await?;
            } else {
                self.copy(&source, dst, overwrite).await?;
                if kind == FileTaskType::Move {
                    if root(&source).is_some() {
                        self.remove(&source).await?;
                    } else {
                        tasks
                            .delete_selected(vec![source.clone()], &mut Vec::new())
                            .await?;
                    }
                }
            }
            done.push(source);
        }
        Ok(())
    }

    pub async fn archive(
        &self,
        state: &crate::runtime::Runtime,
        mut paths: Vec<String>,
        target: String,
        pack: bool,
    ) -> Result<()> {
        let _guard = state.cache_changes.read().await;
        let scratch = plain_libs::temporary::Builder::new().tempdir_in(state.cache.root())?;
        for path in &mut paths {
            if root(path).is_some() {
                let staged = scratch.path().join(name(Path::new(path))?);
                self.copy(path, text(&staged)?, false).await?;
                *path = text(&staged)?.into();
            }
        }
        let destination = if root(&target).is_some() {
            text(&scratch.path().join("output"))?.to_owned()
        } else {
            target.clone()
        };
        let output = if pack {
            super::super::archive_operations::pack(&self.0, paths, destination, state.stop.clone()).await
        } else {
            super::super::archive_operations::unpack(
                &self.0,
                paths.remove(0),
                destination,
                state.stop.clone(),
            )
            .await
        }
        .map_err(plain_libs::anyhow::Error::msg)?;
        if root(&target).is_some() {
            self.copy(&output, &target, false).await?;
        }
        Ok(())
    }
}
