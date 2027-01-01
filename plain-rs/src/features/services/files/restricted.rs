use super::{file_tasks::named_directory, platform::FilePlatform};
use crate::features::{capability::Capability, services::capabilities};
use plain_libs::{
    anyhow::{Result, anyhow, ensure},
    filesystem::{
        browse::{Page, Plan},
        record::FileRecord,
        writes::Operation,
    },
    serde_json,
};
use std::{path::Path, sync::Arc};
use tokio::io::AsyncWriteExt;

mod transfer;

#[derive(serde::Serialize)]
#[serde(tag = "command", rename_all = "UPPERCASE")]
enum Command<'a> {
    List { count: bool },
    Stat { count: bool },
    Read,
    Create,
    Write,
    Mkdir,
    Rename { destination: &'a str },
    Delete,
}

#[derive(Clone)]
pub struct RestrictedFiles(Arc<FilePlatform>);

#[derive(serde::Deserialize)]
struct Entry {
    name: String,
    directory: bool,
    modified: i64,
    size: i64,
    #[serde(default)]
    children: i32,
    #[serde(default)]
    visible: i32,
}

impl Entry {
    fn child_count(&self, show_hidden: bool) -> i32 {
        if show_hidden {
            self.children
        } else {
            self.visible
        }
    }

    fn record(self, path: String, show_hidden: bool) -> FileRecord {
        FileRecord {
            child_count: self.child_count(show_hidden),
            name: self.name,
            path,
            permission: "rw".into(),
            created_at: None,
            updated_at: self.modified,
            size: self.size,
            is_dir: self.directory,
            file_id: String::new(),
        }
    }
}

fn root(path: &str) -> Option<&str> {
    let volume = path.strip_prefix("/storage/")?;
    let (id, rest) = volume.split_once('/')?;
    let rest = if id == "emulated" {
        let (user, rest) = rest.split_once('/')?;
        user.parse::<u32>().ok()?;
        rest
    } else {
        if id.is_empty() || id == "." || id == ".." {
            return None;
        }
        rest
    };
    let folder = rest.strip_prefix("Android/")?.split('/').next()?;
    matches!(folder, "data" | "obb")
        .then(|| &path[..path.len() - rest.len() + "Android/".len() + folder.len()])
}

impl RestrictedFiles {
    pub async fn select<'a>(
        platform: &Arc<FilePlatform>,
        local: bool,
        paths: impl IntoIterator<Item = &'a str>,
    ) -> Result<Option<Self>> {
        if !local || !paths.into_iter().any(|p| root(p).is_some()) {
            return Ok(None);
        }
        if !capabilities::snapshot(&platform.host)
            .await?
            .contains(&Capability::Adb)
        {
            return Ok(None);
        }
        Ok(Some(Self(platform.clone())))
    }

    async fn call<T: serde::de::DeserializeOwned>(&self, command: Command<'_>, path: &str) -> Result<T> {
        #[derive(serde::Serialize)]
        struct Request<'a> {
            path: &'a str,
            #[serde(flatten)]
            command: Command<'a>,
        }
        let base = root(path).ok_or_else(|| anyhow!("Invalid system folder"))?;
        ensure!(
            !path.split('/').any(|part| matches!(part, "." | "..")),
            "Invalid file path"
        );
        ensure!(
            !self.0.is_protected_file(Path::new(path)),
            "Private application file"
        );
        if let Command::Rename { destination: dst } = &command {
            ensure!(
                root(dst) == Some(base) && !self.0.is_protected_file(Path::new(dst)),
                "Invalid destination"
            );
        }
        let params = serde_json::to_value(Request { path, command })?;
        let reply = self
            .0
            .host
            .call("systemRestrictedFile", params)
            .await
            .map_err(plain_libs::anyhow::Error::msg)?;
        Ok(serde_json::from_value(reply)?)
    }

    pub async fn stat(&self, path: &str) -> Result<Option<FileRecord>> {
        let entry: Option<Entry> = self.call(Command::Stat { count: false }, path).await?;
        Ok(entry.map(|e| e.record(path.into(), false)))
    }

    pub async fn count_roots(&self, items: &mut [FileRecord], show_hidden: bool) -> Result<()> {
        for item in items {
            let path = item.path.as_str();
            if item.is_dir && root(path) == Some(path) {
                let entry: Option<Entry> = self.call(Command::Stat { count: true }, path).await?;
                if let Some(entry) = entry {
                    item.child_count = entry.child_count(show_hidden);
                }
            }
        }
        Ok(())
    }

    async fn list(&self, path: &str, plan: Option<&Plan>) -> Result<Vec<FileRecord>> {
        let entries: Vec<Entry> = self
            .call(
                Command::List {
                    count: plan.is_some_and(|p| p.count_children && !p.count_only),
                },
                path,
            )
            .await?;
        let mut rows = Vec::with_capacity(entries.len());
        for entry in entries {
            let child = named_directory(path, &entry.name)?.join(&entry.name);
            rows.push(entry.record(
                child.to_string_lossy().into_owned(),
                plan.is_some_and(|p| p.show_hidden),
            ));
        }
        Ok(rows)
    }

    pub async fn preview(
        &self,
        state: &crate::runtime::Runtime,
        reference: String,
    ) -> Result<std::path::PathBuf> {
        let (archive, _) = reference
            .split_once("!zip!/")
            .ok_or_else(|| anyhow!("Archive entry reference required"))?;
        let file = self.open(archive, Command::Read).await?.into_std().await;
        let cache = state.cache.shared_previews().join("archives");
        tokio::task::spawn_blocking(move || super::zip_entries::extract_file(&cache, &reference, file))
            .await?
            .map_err(plain_libs::anyhow::Error::msg)
    }

    pub async fn page(&self, plan: Plan) -> Result<Page> {
        if let Some(archive) = plan.archive_path() {
            let file = self.open(archive, Command::Read).await?.into_std().await;
            return tokio::task::spawn_blocking(move || {
                let entries = super::archive_listing::list_file(&plan.root, file)?;
                Ok(plan.archive_page(entries)?)
            })
            .await?;
        }
        let mut dirs = vec![plan.root.clone()];
        let mut rows = Vec::new();
        while let Some(dir) = dirs.pop() {
            for row in self.list(&dir, Some(&plan)).await? {
                if !plan.show_hidden && row.name.starts_with('.') {
                    continue;
                }
                if plan.recursive && row.is_dir {
                    dirs.push(row.path.clone());
                }
                rows.push(row);
            }
        }
        Ok(plan.records_page(rows))
    }

    #[cfg(unix)]
    async fn open(&self, path: &str, command: Command<'_>) -> Result<tokio::fs::File> {
        use std::os::fd::FromRawFd;
        let fd: i32 = self.call(command, path).await?;
        ensure!(fd >= 0, "Invalid file descriptor");
        // The in-process Android adapter transfers ownership with detachFd().
        Ok(tokio::fs::File::from_std(unsafe {
            std::fs::File::from_raw_fd(fd)
        }))
    }

    #[cfg(not(unix))]
    async fn open(&self, _: &str, _: Command<'_>) -> Result<tokio::fs::File> {
        plain_libs::anyhow::bail!("File descriptors unavailable")
    }

    pub async fn write(&self, operation: Operation) -> Result<FileRecord> {
        let path = operation.path();
        match &operation {
            Operation::CreateDirectory { .. } => self.call::<()>(Command::Mkdir, path).await?,
            Operation::CreateFile { .. } => {
                if let Some(record) = self.stat(path).await? {
                    ensure!(!record.is_dir, "Regular file required");
                    return Ok(record);
                }
                self.open(path, Command::Create).await?.sync_all().await?;
            }
            Operation::WriteText {
                content, overwrite, ..
            } => {
                let mut output = self
                    .open(
                        path,
                        if *overwrite {
                            Command::Write
                        } else {
                            Command::Create
                        },
                    )
                    .await?;
                output.write_all(content.as_bytes()).await?;
                output.flush().await?;
                output.sync_all().await?;
            }
        }
        self.0.invalidate_mount_size(Path::new(path));
        self.stat(path)
            .await?
            .ok_or_else(|| anyhow!("Missing file after write"))
    }

    pub async fn rename(&self, path: &str, name: &str) -> Result<String> {
        let parent = Path::new(path)
            .parent()
            .and_then(Path::to_str)
            .ok_or_else(|| anyhow!("Missing parent"))?;
        let target = named_directory(parent, name)?
            .join(name)
            .to_string_lossy()
            .into_owned();
        self.call::<()>(Command::Rename { destination: &target }, path)
            .await?;
        Ok(target)
    }
}

#[cfg(test)]
#[path = "../../../../../tests/plain-rs/unit/features/services/files/restricted.rs"]
mod tests;
