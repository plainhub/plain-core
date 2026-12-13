use crate::features::enums::DataType;
use crate::features::files::trash::Trash;
use crate::features::media::actions::Action;
use crate::features::services::files::file_tasks::*;
use crate::features::services::files::media_actions::MediaActionReceipt;
use plain_libs::rusqlite::OptionalExtension;

impl FileTasks {
    pub async fn run_media_query(
        self: &Arc<Self>,
        client: &str,
        kind: DataType,
        action: Action,
        query: &str,
        destination: &str,
        local: bool,
        browser: Option<String>,
    ) -> Result<MediaActionReceipt> {
        let (ids, from_trash) = self.media_actions.select_query(kind, action, query).await?;
        if action == Action::Move || ids.iter().any(|id| super::super::photo_catalog::system_id(id).is_some()) {
            return self.media_actions.run_selected(kind, action, ids, destination, local, browser).await;
        }
        if ids.is_empty() {
            return Ok(MediaActionReceipt::completed(0));
        }
        let task_type = match action {
            Action::Trash => FileTaskType::Trash,
            Action::Restore => FileTaskType::Restore,
            Action::Delete => FileTaskType::Delete,
            Action::Move => unreachable!(),
        };
        let files = self.clone();
        let task = self.service()?.run_media(client, task_type, async move {
            let mut done = Vec::new();
            let host = &files.hooks.platform.host;
            let result = if host.uses_system_media_catalog() && !host.startup().system_media_trash {
                files.run_filesystem_media(kind, action, ids, &mut done).await
            } else {
                files.media_actions.run_batches(kind, action, ids, from_trash, String::new(), Some(&mut done)).await.map(|_| ())
            };
            (done, result)
        }).await?;
        if task.status == FileTaskStatus::Error {
            bail!("{}", task.error);
        }
        Ok(MediaActionReceipt::completed(task.completed_paths.len().try_into()?))
    }

    async fn run_filesystem_media(
        &self,
        kind: DataType,
        action: Action,
        ids: Vec<String>,
        done: &mut Vec<String>,
    ) -> Result<()> {
        let platform = &self.hooks.platform;
        let host = &platform.host;
        let count = if action == Action::Trash {
            let paths = crate::features::services::files::media_provider::trash_source_paths(
                host, kind, &ids,
            )
            .await
            .map_err(plain_libs::anyhow::Error::msg)?;
            let count = self
                .trash_paths_with_media_type(paths.clone(), Some(kind), done)
                .await?;
            platform.scan(&paths).await?;
            count
        } else {
            let store = Trash::new(platform.db.clone());
            let paths = ids
                .iter()
                .map(|id| {
                    let item = store
                        .load_item(id)?
                        .ok_or_else(|| anyhow!("Media trash item not found"))?;
                    item.path
                        .into_os_string()
                        .into_string()
                        .map_err(|_| anyhow!("Invalid trash path encoding"))
                })
                .collect::<Result<Vec<_>>>()?;
            if action == Action::Restore {
                self.restore_paths(paths, done).await?
            } else {
                self.purge_media_paths(paths, done).await?
            }
        };
        if count != 0 {
            crate::features::services::files::catalog_events::publish(&self.hooks.events, [kind.kind()]);
        }
        Ok(())
    }

    pub async fn trash_paths(&self, paths: Vec<String>) -> Result<usize> {
        self.trash_paths_with_media_type(paths, None, &mut Vec::new()).await
    }

    pub async fn trash_selection(
        &self,
        paths: Vec<String>,
        done: &mut Vec<String>,
    ) -> Result<usize> {
        self.trash_paths_with_media_type(paths, None, done).await
    }

    async fn trash_paths_with_media_type(
        &self,
        paths: Vec<String>,
        media_type: Option<DataType>,
        done: &mut Vec<String>,
    ) -> Result<usize> {
        let _guard = self.deletion_lock.lock().await;
        let mut roots = Vec::with_capacity(paths.len());
        let mut files = Vec::new();
        let provider = self.has_provider_trash();
        for path in paths {
            plain_libs::filesystem::deletion::validate(Path::new(&path))?;
            self.hooks.platform.authorize(&path, true).await?;
            let root =
                crate::features::services::files::file_task_media::normalized(Path::new(&path))
                    .await?;
            if crate::features::files::trash::is_trashed_path(&root) {
                bail!("File is already in trash");
            }
            let metadata = tokio::fs::symlink_metadata(&root).await?;
            if provider && metadata.is_file() {
                files.push(root.clone());
            }
            roots.push((root, path));
        }
        let mut identities = std::collections::HashMap::new();
        for batch in files.chunks(128) {
            for row in crate::features::services::files::file_task_media::lookup(
                &self.hooks.platform,
                batch,
            )
            .await?
            {
                identities.insert(row.path.clone(), row);
            }
        }
        let trash = Trash::new(self.hooks.platform.db.clone());
        let mut count = 0;
        for (root, path) in roots {
            let identity = identities.get(&root);
            if let Some(identity) = identity {
                let kind = DataType::from_kind(identity.media_type)
                    .ok_or_else(|| anyhow!("Unknown media type"))?;
                self.media_actions
                    .apply_file(kind, Action::Trash, identity.file_id.clone(), root.clone())
                    .await?;
            } else {
                trash
                    .trash_paths_with_media_type(vec![root.clone()], media_type)
                    .await?;
            }
            self.hooks.platform.invalidate_mount_size(Path::new(&path));
            count += 1;
            done.push(path);
            if identity.is_some() {
                continue;
            }
            self.hooks
                .duration_cache
                .invalidate_paths(&[], &[root.clone()])?;
            let prefs = self.hooks.prefs.clone();
            self.hooks
                .audio
                .run(move |db, engine| {
                    let trashed = if let Some(id) = db.audio_current_file_id() {
                        db.with_conn(|conn| {
                            conn.query_row(
                                "SELECT trashed FROM file_catalog WHERE id=?1",
                                [id],
                                |row| row.get::<_, bool>(0),
                            )
                            .optional()
                        })?
                        .unwrap_or(false)
                    } else {
                        false
                    };
                    if trashed {
                        crate::features::media::audio::commands::clear_engine(db, &prefs, engine)?;
                    }
                    Ok(())
                })
                .await
                .map_err(|error| anyhow!(error.to_string()))?;
        }
        if count > 0 {
            let _ = self.hooks.events.send(WsEvent::volume_changed());
        }
        Ok(count)
    }

    pub async fn restore_paths(
        &self,
        references: Vec<String>,
        done: &mut Vec<String>,
    ) -> Result<usize> {
        let _guard = self.deletion_lock.lock().await;
        let trash = Trash::new(self.hooks.platform.db.clone());
        let mut count = 0;
        let mut current = self.selected_provider_trash(&references).await?;
        for reference in references {
            if let Some(restored) = self
                .apply_provider_path(
                    &reference,
                    crate::features::media::actions::Action::Restore,
                    &mut current,
                )
                .await?
            {
                if !restored {
                    bail!("Trash item not found");
                }
                done.push(reference);
                count += 1;
                continue;
            }
            let absolute = Path::new(&reference).is_absolute();
            if absolute {
                self.hooks.platform.authorize(&reference, false).await?;
            }
            let store = trash.clone();
            let (reference, prepared) = tokio::task::spawn_blocking(move || {
                let prepared = store.prepare_restore(&reference)?;
                Ok::<_, plain_libs::anyhow::Error>((reference, prepared))
            }).await??;
            self.hooks
                .platform
                .authorize(&prepared.item.original_path, true)
                .await?;
            let physical = Trash::physical_path(&prepared.item)
                .to_string_lossy()
                .into_owned();
            if !absolute {
                self.hooks.platform.authorize(&physical, false).await?;
            }
            let store = trash.clone();
            let restored = tokio::task::spawn_blocking(move || store.restore_blocking(prepared)).await??;
            done.push(reference);
            if let Some(kinds) = restored.indexed_directory
                && !self.hooks.platform.host.uses_system_media_catalog()
            {
                self.hooks.platform.invalidate_mount_size(Path::new(&restored.path));
                crate::features::services::files::catalog_events::publish(
                    &self.hooks.events, kinds.into_iter().map(|kind| kind.data_type().kind()),
                );
                count += 1;
                continue;
            }
            self.hooks
                .scan_completed(
                    FileTaskType::Copy,
                    &CompletedOp {
                        src: physical,
                        dst: restored.path,
                    },
                )
                .await?;
            count += 1;
        }
        Ok(count)
    }
    async fn purge_media_paths(&self, paths: Vec<String>, done: &mut Vec<String>) -> Result<usize> {
        let _guard = self.deletion_lock.lock().await;
        let mut provider = self.selected_provider_trash(&paths).await?;
        let trash = Trash::new(self.hooks.platform.db.clone());
        let mut count = 0;
        for path in paths {
            if self.purge_entry(&path, &mut provider, &trash).await? {
                done.push(path);
                count += 1;
            }
        }
        if count > 0 {
            let _ = self.hooks.events.send(WsEvent::volume_changed());
        }
        Ok(count)
    }

    pub(super) async fn purge_entry(
        &self,
        path: &str,
        provider: &mut std::collections::HashMap<std::path::PathBuf, (String, DataType)>,
        trash: &Trash,
    ) -> Result<bool> {
        if let Some(deleted) = self
            .apply_provider_path(path, Action::Delete, provider)
            .await?
        {
            return Ok(deleted);
        }
        let Some(item) = trash.resolve_item(path)? else {
            return Ok(false);
        };
        self.hooks
            .platform
            .authorize(&item.path.to_string_lossy(), true)
            .await?;
        trash.delete_trash_by_path(&item.id).await?;
        Ok(true)
    }

    pub async fn trashed(
        &self,
        offset: usize,
        limit: usize,
        query: String,
    ) -> Result<Vec<plain_libs::filesystem::record::FileRecord>> {
        if limit == 0 {
            return Ok(Vec::new());
        }
        let db = self.hooks.platform.db.clone();
        let provider = self.provider_trash().await?.into_iter().map(|(row, _)| row).collect();
        let rows = tokio::task::spawn_blocking(move || {
            Trash::new(db).list_with(provider, 0, usize::MAX, &query)
        })
        .await??;
        let platform = &self.hooks.platform;
        let mut candidates = rows.into_iter();
        let mut skip = offset;
        let mut records = Vec::new();
        while records.len() < limit {
            let batch: Vec<_> = candidates.by_ref()
                .take(skip.saturating_add(limit - records.len()))
                .collect();
            if batch.is_empty() {
                break;
            }
            let paths = batch.iter().map(|row| row.path.to_string_lossy().into_owned()).collect::<Vec<_>>();
            platform.authorize_metadata_paths(&paths).await?;
            let excluded = platform.protected_files();
            (skip, records) = tokio::task::spawn_blocking(move || {
                for row in batch {
                    let result = if skip > 0 {
                        std::fs::symlink_metadata(&row.path).map(|_| None)
                    } else {
                        excluded.file_row(&row.path, row.name().to_owned(), true).map(Some)
                    };
                    match result {
                        Ok(Some(record)) => records.push(record),
                        Ok(None) => skip -= 1,
                        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
                        Err(error) => return Err(error),
                    }
                }
                Ok((skip, records))
            })
            .await??;
        }
        Ok(records)
    }
    pub async fn trash_count(&self, query: String) -> Result<usize> {
        let db = self.hooks.platform.db.clone();
        let needle = query.trim().to_lowercase();
        let provider = self
            .provider_trash()
            .await?
            .into_iter()
            .filter(|(row, _)| row.original_path.to_lowercase().contains(&needle))
            .count();
        Ok(provider
            + tokio::task::spawn_blocking(move || Trash::new(db).trash_count(&query)).await??)
    }
}
