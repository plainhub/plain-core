use crate::features::capability::Capability;
use crate::features::enums::DataType;
use crate::features::media::actions as media_actions;
use crate::features::media::actions::Action;
use crate::features::media::actions::Outcome;
use crate::features::media::audio::commands as audio_commands;
use crate::features::media::audio::playback as audio_playback;
use crate::features::prefs::Prefs;
use crate::features::services::audio::host::Audio;
use crate::features::services::capabilities;
use crate::features::services::files::media_action_io;
use crate::features::services::images::index::ImageIndex;
use crate::infrastructure::db::Db;
use crate::infrastructure::events::{ACTION_FINISHED, WsEvent};
use crate::infrastructure::host::bridge::Host;
use plain_libs::anyhow::Result;
use std::collections::VecDeque;
use std::sync::{Arc, Mutex};
use tokio::sync::broadcast;

const RECENT_DELETE_RESULTS: usize = 256;

pub struct MediaActions {
    #[cfg(feature = "runtime-media")]
    scans: Arc<crate::features::services::files::media_scans::MediaScans>,
    platform: Arc<crate::features::services::files::platform::FilePlatform>,
    duration_cache: Arc<crate::features::media::duration_cache::DurationCache>,
    photo_delete: Arc<tokio::sync::Mutex<()>>,
    delete_results: Mutex<VecDeque<WsEvent>>,
    db: Arc<Db>,
    host: Arc<Host>,
    audio: Arc<Audio>,
    index: Arc<ImageIndex>,
    prefs: Arc<Prefs>,
    events: tokio::sync::broadcast::Sender<crate::infrastructure::events::WsEvent>,
}
#[derive(Debug)]
pub struct MediaActionReceipt {
    pub affected_count: i32,
    pub confirmation_id: Option<String>,
}
impl MediaActionReceipt {
    pub(super) fn completed(affected_count: i32) -> Self {
        Self { affected_count, confirmation_id: None }
    }
}

pub struct Completed {
    pub affected_count: i32,
    pub failed_ids: Vec<String>,
}
impl MediaActions {
    pub fn new(
        #[cfg(feature = "runtime-media")] scans: Arc<
            crate::features::services::files::media_scans::MediaScans,
        >,
        platform: Arc<crate::features::services::files::platform::FilePlatform>,
        db: Arc<Db>,
        host: Arc<Host>,
        audio: Arc<Audio>,
        index: Arc<ImageIndex>,
        prefs: Arc<Prefs>,
        events: tokio::sync::broadcast::Sender<crate::infrastructure::events::WsEvent>,
        duration_cache: Arc<crate::features::media::duration_cache::DurationCache>,
    ) -> Self {
        Self {
            #[cfg(feature = "runtime-media")]
            scans,
            photo_delete: Arc::new(tokio::sync::Mutex::new(())),
            delete_results: Mutex::default(),
            platform,
            duration_cache,
            db,
            host,
            audio,
            index,
            prefs,
            events,
        }
    }

    pub fn subscribe_delete_results(
        &self,
        client: &str,
    ) -> (broadcast::Receiver<WsEvent>, VecDeque<String>) {
        let results = self.delete_results.lock().unwrap();
        let receiver = self.events.subscribe();
        let history = results
            .iter()
            .filter(|event| event.target_cid.as_deref() == Some(client))
            .map(|event| event.payload.clone())
            .collect();
        (receiver, history)
    }

    fn publish_delete_result(&self, client: &str, confirmation_id: String, success: bool) {
        let payload = plain_libs::serde_json::json!({
            "confirmationId": confirmation_id, "success": success,
        });
        let event = WsEvent::targeted(ACTION_FINISHED, payload.to_string(), client);
        let mut results = self.delete_results.lock().unwrap();
        if results.len() == RECENT_DELETE_RESULTS {
            results.pop_front();
        }
        results.push_back(event.clone());
        let _ = self.events.send(event);
    }

    pub(super) async fn select_query(
        &self,
        kind: DataType,
        action: Action,
        query: &str,
    ) -> Result<(Vec<String>, bool)> {
        if action == Action::Move {
            let capabilities = media_action_io::capability_list(&self.host).await?;
            capabilities::require_list(&capabilities, Capability::MediaMove)?;
        }
        let from_trash = matches!(action, Action::Restore | Action::Delete);
        if !matches!(
            kind,
            DataType::Audio | DataType::Video | DataType::Image | DataType::Doc
        ) {
            plain_libs::anyhow::bail!("unsupported media kind");
        }
        let ids = crate::features::services::files::catalog::MediaCatalog::new(
            self.db.clone(),
            self.host.clone(),
            self.prefs.clone(),
        )
        .ids(kind, query, from_trash)
        .await
        .map_err(plain_libs::anyhow::Error::msg)?;
        Ok((ids, from_trash))
    }

    pub(super) async fn run_query(
        self: &Arc<Self>,
        kind: DataType,
        action: Action,
        query: &str,
        dest_dir: &str,
        local: bool,
        browser: Option<String>,
    ) -> Result<MediaActionReceipt> {
        let (ids, from_trash) = self.select_query(kind, action, query).await?;
        if action == Action::Delete && ids.iter().any(|id| super::photo_catalog::system_id(id).is_some()) {
            let permit = self.photo_delete.clone().try_lock_owned()
                .map_err(|_| plain_libs::anyhow::anyhow!("A system photo deletion is already waiting for confirmation"))?;
            if !local {
                let client = browser.ok_or("System photo deletion requires a signed-in browser")
                    .map_err(plain_libs::anyhow::Error::msg)?;
                let confirmation_id = crate::features::record_id::generate();
                let event_id = confirmation_id.clone();
                let service = self.clone();
                tokio::spawn(async move {
                    let result = service.delete_from_browser(kind, ids, &client).await;
                    drop(permit);
                    if let Err(error) = &result {
                        log::warn!("System photo deletion did not complete: {error}");
                    }
                    service.publish_delete_result(&client, event_id, result.is_ok_and(|count| count > 0));
                });
                return Ok(MediaActionReceipt { affected_count: 0, confirmation_id: Some(confirmation_id) });
            }
            return self.finish_query(kind, action, ids, from_trash, dest_dir)
                .await.map(MediaActionReceipt::completed);
        }
        self.finish_query(kind, action, ids, from_trash, dest_dir)
            .await.map(MediaActionReceipt::completed)
    }

    async fn delete_from_browser(&self, kind: DataType, ids: Vec<String>, client: &str) -> Result<i32> {
        plain_libs::anyhow::ensure!(
            self.db.session_get(client)?.is_some_and(|session| session.r#type == crate::features::sessions::SessionType::Login),
            "Browser session unavailable"
        );
        let feature = match kind {
            DataType::Image => crate::features::access::AccessFeature::Images,
            DataType::Video => crate::features::access::AccessFeature::Videos,
            _ => plain_libs::anyhow::bail!("Unsupported system photo deletion"),
        };
        plain_libs::anyhow::ensure!(
            crate::features::services::device::access::is_enabled(&self.prefs, &[feature]),
            "Browser media access unavailable"
        );
        self.finish_query(kind, Action::Delete, ids, true, "").await
    }

    async fn finish_query(
        &self,
        kind: DataType,
        action: Action,
        ids: Vec<String>,
        from_trash: bool,
        dest_dir: &str,
    ) -> Result<i32> {
        if action == Action::Delete && !super::photo_catalog::delete_assets(&self.host, &ids).await
            .map_err(plain_libs::anyhow::Error::msg)? {
            return Ok(0);
        }
        let result = self
            .run_batches(kind, action, ids, from_trash, dest_dir.to_owned())
            .await?;
        let affected = result.affected_count;
        let failed = result.failed_ids.len();
        if failed != 0 {
            return Err(plain_libs::anyhow::anyhow!(
                "{}: {failed} media actions failed ({affected} completed)",
                format!("{action:?}").to_uppercase()
            ));
        }
        Ok(affected)
    }
    async fn run_batches(
        &self,
        kind: DataType,
        action: Action,
        requested: Vec<String>,
        from_trash: bool,
        dest_dir: String,
    ) -> Result<Completed> {
        if !matches!(
            kind,
            DataType::Audio | DataType::Video | DataType::Image | DataType::Doc
        ) {
            plain_libs::anyhow::bail!("unsupported media kind");
        }
        if requested.iter().any(String::is_empty) {
            plain_libs::anyhow::bail!("invalid media selection");
        }
        let mut seen = std::collections::HashSet::new();
        let ids = requested
            .into_iter()
            .filter(|id| seen.insert(id.clone()))
            .collect::<Vec<_>>();
        let mut completed = Completed {
            affected_count: 0,
            failed_ids: vec![],
        };
        for batch in ids.chunks(500) {
            let result = self
                .apply(kind, action, batch.to_vec(), from_trash, dest_dir.clone(), None)
                .await?;
            if result.affected_count > 0 {
                self.notify_content_changed();
            }
            completed.affected_count = completed
                .affected_count
                .checked_add(result.affected_count)
                .ok_or_else(|| plain_libs::anyhow::Error::msg("Media action count overflow"))?;
            completed.failed_ids.extend(result.failed_ids);
        }
        Ok(completed)
    }

    pub(super) async fn apply_file(
        &self,
        kind: DataType,
        action: Action,
        id: String,
        expected_path: String,
    ) -> Result<()> {
        let from_trash = matches!(action, Action::Restore | Action::Delete);
        let result = self.apply(kind, action, vec![id], from_trash, String::new(), Some(expected_path)).await?;
        if result.affected_count != 1 {
            plain_libs::anyhow::bail!("Media provider did not complete the selected file operation");
        }
        // File restore tasks publish once after all paths are processed.
        if action != Action::Restore {
            self.notify_content_changed();
        }
        Ok(())
    }

    fn notify_content_changed(&self) {
        let _ = self.events.send(WsEvent::broadcast("CONTENT_CHANGED", "{}".into()));
    }

    async fn apply(
        &self,
        r#type: DataType,
        action: Action,
        requested: Vec<String>,
        from_trash: bool,
        dest_dir: String,
        expected_path: Option<String>,
    ) -> Result<Completed> {
        let invalid = Outcome {
            successful: Vec::new(),
            failed_ids: requested.clone(),
        };
        media_actions::validate(r#type, action, &requested, &invalid)?;
        if requested.is_empty() {
            return Ok(Completed {
                affected_count: 0,
                failed_ids: Vec::new(),
            });
        }
        if action == Action::Move && dest_dir.is_empty() {
            plain_libs::anyhow::bail!("media destination required");
        }
        let operation = media_action_io::Operation::prepare(
            &self.host,
            &self.platform,
            r#type,
            action,
            requested,
            from_trash,
            dest_dir,
            expected_path,
            #[cfg(feature = "runtime-media")]
            self.scans.clone(),
        )
        .await
        .map_err(plain_libs::anyhow::Error::msg)?;
        let result = if r#type == DataType::Audio {
            let prefs = self.prefs.clone();
            self.audio
                .run(move |db, engine| {
                    let before = audio_playback::snapshot(db)?;
                    operation.complete(db, |outcome| {
                        let count =
                            media_actions::cleanup(db, r#type, action, &outcome.successful)?;
                        if action != Action::Restore
                            && !before.path.is_empty()
                            && outcome
                                .successful
                                .iter()
                                .any(|item| item.path == before.path)
                        {
                            if action == Action::Move {
                                audio_commands::clear_engine(db, &prefs, engine)?;
                            } else {
                                audio_commands::command(
                                    db,
                                    &prefs,
                                    engine,
                                    audio_commands::Action::Clear,
                                    0,
                                    1.0,
                                )?;
                            }
                        }
                        Ok((count, outcome))
                    })
                })
                .await?
        } else {
            let db = self.db.clone();
            let index = self.index.clone();
            tokio::task::spawn_blocking(move || {
                operation.complete(&db, |outcome| {
                    if outcome.successful.is_empty() {
                        return Ok((0, outcome));
                    }
                    let count = if r#type == DataType::Image && action != Action::Restore {
                        index.update_cache(|db| {
                            media_actions::cleanup(db, r#type, action, &outcome.successful)
                        })?
                    } else {
                        media_actions::cleanup(&db, r#type, action, &outcome.successful)?
                    };
                    Ok((count, outcome))
                })
            })
            .await??
        };
        let (affected, outcome) = result;
        let completed_ids: Vec<_> = outcome
            .successful
            .iter()
            .map(|item| item.id.clone())
            .collect();
        if matches!(r#type, DataType::Audio | DataType::Video) {
            self.duration_cache
                .remove(r#type.media_type_str().unwrap(), &completed_ids)?;
        }
        if !completed_ids.is_empty() {
            crate::features::services::files::catalog_events::publish(
                &self.events,
                [r#type.kind()],
            );
        }
        Ok(Completed {
            affected_count: affected.try_into()?,
            failed_ids: outcome.failed_ids,
        })
    }
}
