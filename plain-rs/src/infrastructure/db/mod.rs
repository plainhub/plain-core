#[cfg(any(feature = "chat", feature = "library"))]
pub(crate) mod key_blob;
pub mod key_value_error;
use plain_libs::rusqlite::Connection;
#[cfg(all(feature = "chat", feature = "library"))]
mod media_paths;
mod state;
use std::path::Path;
use std::sync::{Arc, Mutex};

#[cfg(any(feature = "chat", feature = "library", feature = "sqlite_browse"))]
mod repositories;
#[cfg(feature = "chat")]
pub(crate) use repositories::channel::{CHANNEL_COLS, row_to_channel};
#[cfg(feature = "chat")]
pub(crate) use repositories::chat::{CHAT_COLS, row_to_chat};
#[cfg(feature = "chat")]
pub(crate) use repositories::peer::{PEER_COLS, row_to_peer};
#[cfg(any(feature = "chat", feature = "library", feature = "sqlite_browse"))]
mod models;
#[cfg(any(feature = "chat", feature = "library"))]
mod schema;
#[cfg(feature = "runtime")]
pub(crate) mod starter_data;

#[cfg(feature = "sqlite_browse")]
pub use repositories::browse;
#[cfg(feature = "sqlite_browse")]
pub use repositories::devtools;
#[cfg(feature = "library")]
pub use repositories::{
    audio_catalog, audio_queue, favorite_folder, files, image_catalog, image_editor_project,
    media_play_history, notes_feeds, tag,
};
#[cfg(feature = "library")]
pub use repositories::volume_bookmarks::VolumeBookmark;
#[cfg(feature = "chat")]
pub use repositories::{bookmark, chat_store};

#[cfg(all(feature = "chat", feature = "sqlite_browse"))]
pub use crate::infrastructure::db::browse::TableColumnMeta;
#[cfg(feature = "library")]
pub use models::{
    ArchivedConversationRow, AuditEventClient, AuditEventRow, ClipboardRow, FavoriteFolderRow, FileKind, FileRow,
    HISTORY_KEEP, ImageEmbeddingRow, FileIndexMode, FileIndexScanStatus, MediaPlayHistoryRow, Playlist, PlaylistItem,
    PomodoroItemRow, QueueItem, SessionRow, ShareRow, TagRelationRow, TagRow, TrashedMessageRow,
    VolumeRow,
};
#[cfg(feature = "chat")]
pub use models::{DAppFile, DChannel, DChat, DNearbyDeviceCache, DPeer};
#[cfg(feature = "chat")]
pub use repositories::db_time::{iso_from_unix_millis, now_iso, now_millis};

pub(crate) fn json_param(value: &(impl serde::Serialize + ?Sized)) -> plain_libs::rusqlite::Result<String> {
    plain_libs::serde_json::to_string(value)
        .map_err(|e| plain_libs::rusqlite::Error::ToSqlConversionFailure(Box::new(e)))
}

#[derive(Clone)]
pub struct Db(
    Arc<Mutex<Connection>>,
    Arc<state::State>,
    #[cfg(feature = "library")] Arc<crate::features::media::audio::state::Runtime>,
    #[cfg(feature = "library")] Arc<crate::features::media::audio::state::Runtime>,
    #[cfg(feature = "library")] Arc<plain_libs::kv::Db>,
);

impl Db {
    #[cfg(feature = "chat")]
    pub fn replay(&self) -> &crate::infrastructure::transport::replay::ReplayCache {
        &self.1.replay
    }

    pub fn open(db_path: &Path) -> plain_libs::rusqlite::Result<Self> {
        #[cfg(feature = "library")]
        {
            Self::open_audio(db_path)
        }
        #[cfg(not(feature = "library"))]
        {
            let mut connection = Self::open_connection(db_path)?;
            let state = state::State::new(&mut connection)?;
            Ok(Self(Arc::new(Mutex::new(connection)), Arc::new(state)))
        }
    }

    #[cfg(feature = "library")]
    fn open_audio(db_path: &Path) -> plain_libs::rusqlite::Result<Self> {
        let mut connection = Self::open_connection(db_path)?;
        let state = state::State::new(&mut connection)?;
        let connection = Arc::new(Mutex::new(connection));
        let store = Arc::new(plain_libs::kv::Db::from_connection(connection.clone()));
        let runtime = |key| {
            let current_id = store
                .get(key)
                .map_err(|error| plain_libs::rusqlite::Error::ToSqlConversionFailure(error.into()))?;
            Ok::<_, plain_libs::rusqlite::Error>(Arc::new(
                crate::features::media::audio::state::Runtime::new(key, current_id),
            ))
        };
        let local = runtime("local_audio_current_file_id")?;
        let remote = runtime("remote_audio_current_file_id")?;
        Ok(Self(connection, Arc::new(state), local, remote, store))
    }

    #[cfg(feature = "library")]
    // The queue and library stay shared; only playback state changes.
    pub fn remote_audio(&self) -> Self {
        Self(
            self.0.clone(),
            self.1.clone(),
            self.3.clone(),
            self.2.clone(),
            self.4.clone(),
        )
    }

    #[cfg(feature = "library")]
    pub fn audio_selected_ids(&self) -> Vec<String> {
        [&self.2, &self.3]
            .iter()
            .filter_map(|runtime| runtime.read(|state| state.current_file_id.clone()))
            .collect()
    }

    #[cfg(feature = "library")]
    pub fn key_values(&self) -> Arc<plain_libs::kv::Db> {
        self.4.clone()
    }

    #[cfg(feature = "library")]
    pub(crate) fn audio(&self) -> &crate::features::media::audio::state::Runtime {
        &self.2
    }

    #[cfg(feature = "library")]
    pub(crate) fn audio_transaction<T>(
        &self,
        operation: impl FnOnce(
            &plain_libs::rusqlite::Transaction<'_>,
            &mut crate::features::media::audio::state::State,
        ) -> crate::infrastructure::error::DomainResult<T>,
    ) -> crate::infrastructure::error::DomainResult<T> {
        self.audio().transaction(self, operation)
    }

    fn open_connection(db_path: &Path) -> plain_libs::rusqlite::Result<Connection> {
        let conn = plain_libs::sqlite::open(db_path)?;
        #[cfg(any(feature = "chat", feature = "library"))]
        schema::init(&conn)?;
        #[cfg(feature = "library")]
        repositories::media_file::init(&conn)?;
        #[cfg(feature = "library")]
        repositories::audio_catalog::init(&conn)?;
        #[cfg(feature = "library")]
        repositories::image_catalog::init(&conn)?;
        #[cfg(feature = "library")]
        repositories::files::recover_path_changes(&conn)?;
        Ok(conn)
    }

    #[cfg(feature = "chat")]
    pub(crate) fn app_files_lock(&self) -> std::io::Result<std::sync::MutexGuard<'_, ()>> {
        self.1
            .app_files
            .lock()
            .map_err(|_| std::io::Error::other("app file store lock poisoned"))
    }

    pub fn backup_to(&self, path: &Path, canceled: impl Fn() -> bool) -> Result<(), String> {
        if canceled() {
            return Err("Backup canceled".into());
        }
        std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(path)
            .map_err(|error| error.to_string())?;
        let result = self.with_conn(|source| {
            let mut destination = Connection::open(path).map_err(|error| error.to_string())?;
            {
                let backup = plain_libs::rusqlite::backup::Backup::new(source, &mut destination)
                    .map_err(|error| error.to_string())?;
                loop {
                    if canceled() {
                        return Err("Backup canceled".into());
                    }
                    match backup.step(128).map_err(|error| error.to_string())? {
                        plain_libs::rusqlite::backup::StepResult::Done => break,
                        plain_libs::rusqlite::backup::StepResult::More => {}
                        _ => return Err("Database is busy during backup".into()),
                    }
                }
            }
            destination
                .close()
                .map_err(|(_, error)| error.to_string())?;
            std::fs::File::open(path)
                .and_then(|file| file.sync_all())
                .map_err(|error| error.to_string())
        });
        if result.is_err() {
            let _ = std::fs::remove_file(path);
        }
        result
    }

    #[cfg(feature = "chat")]
    pub fn peer_changes(&self) -> tokio::sync::watch::Receiver<u64> {
        self.1.peers.subscribe()
    }

    fn connection(&self) -> std::sync::MutexGuard<'_, Connection> {
        #[cfg(feature = "runtime")]
        {
            if let Ok(conn) = self.0.try_lock() {
                return conn;
            }
            if tokio::runtime::Handle::try_current().is_ok_and(|handle| {
                handle.runtime_flavor() == tokio::runtime::RuntimeFlavor::MultiThread
            }) {
                return tokio::task::block_in_place(|| self.0.lock().unwrap());
            }
        }
        self.0.lock().unwrap()
    }

    #[cfg(any(feature = "chat", feature = "library"))]
    pub(crate) fn with_reader<T>(&self, read: impl FnOnce(&Connection) -> T) -> T {
        #[cfg(feature = "library")]
        if let Some(reader) = &self.1.reader {
            return read(&reader.lock().unwrap());
        }
        read(&self.connection())
    }

    pub fn with_conn<F, T>(&self, f: F) -> T
    where
        F: FnOnce(&mut Connection) -> T,
    {
        let mut conn = self.connection();
        let result = f(&mut conn);
        #[cfg(all(feature = "chat", feature = "library"))]
        self.1.media_paths.publish(&conn);
        result
    }
}

#[cfg(feature = "chat")]
impl Db {
    pub fn table_columns(&self, table: &str) -> Vec<TableColumnMeta> {
        self.with_conn(|conn| crate::infrastructure::db::browse::table_columns(conn, table))
    }

}

#[cfg(test)]
#[path = "../../../../tests/plain-rs/unit/infrastructure/db/mod.rs"]
mod tests;

#[cfg(all(test, feature = "chat"))]
#[path = "../../../../tests/plain-rs/unit/infrastructure/db/mod.rs"]
mod chat_tests;
#[cfg(all(test, feature = "library"))]
#[path = "../../../../tests/plain-rs/unit/infrastructure/db/mod.rs"]
mod library_tests;

#[cfg(feature = "library")]
pub use models::{
    MediaFileMetadata, MediaFileMetadataAvailability, MediaFileMetadataRead, MediaFileRow,
};

#[cfg(feature = "library")]
pub use repositories::media_file;

#[cfg(all(test, feature = "chat", feature = "library"))]
#[path = "../../../../tests/plain-rs/unit/infrastructure/db/design.rs"]
mod design_tests;

#[cfg(test)]
#[path = "../../../../tests/plain-rs/unit/infrastructure/db/backup.rs"]
mod backup_tests;

pub(crate) fn read_count(row: &plain_libs::rusqlite::Row<'_>, index: usize) -> plain_libs::rusqlite::Result<usize> {
    usize::try_from(row.get::<_, i64>(index)?).map_err(|error| {
        plain_libs::rusqlite::Error::FromSqlConversionFailure(
            index,
            plain_libs::rusqlite::types::Type::Integer,
            error.into(),
        )
    })
}
