use plain_libs::rusqlite::Connection;
use std::sync::Mutex;

#[cfg(all(feature = "chat", feature = "library"))]
pub(super) struct SessionSnapshot {
    pub(super) revision: u64,
    pub(super) rows: std::collections::HashMap<String, super::SessionRow>,
    pub(super) activity_flushing: bool,
    pub(super) activity: plain_libs::utils::write_batch::WriteBatch<(String, String)>,
}

pub(super) struct State {
    #[cfg(feature = "library")]
    pub(super) reader: Option<Mutex<Connection>>,
    #[cfg(all(feature = "chat", feature = "library"))]
    pub(super) media_paths: std::sync::Arc<super::media_paths::MediaPaths>,
    #[cfg(all(feature = "chat", feature = "library"))]
    pub(super) sessions: std::sync::RwLock<SessionSnapshot>,
    #[cfg(all(feature = "chat", feature = "library"))]
    pub(super) session_revision: std::sync::Arc<std::sync::atomic::AtomicU64>,
    #[cfg(feature = "library")]
    pub(super) clipboard: tokio::sync::watch::Sender<()>,
    #[cfg(feature = "chat")]
    pub(super) replay: std::sync::Arc<crate::infrastructure::transport::replay::ReplayCache>,
    pub(super) app_files: Mutex<()>,
    #[cfg(feature = "chat")]
    pub(super) peers: tokio::sync::watch::Sender<u64>,
}

impl State {
    pub(super) fn new(_connection: &mut Connection) -> plain_libs::rusqlite::Result<Self> {
        #[cfg(feature = "library")]
        let reader = match _connection.path().filter(|path| !path.is_empty()) {
            Some(path) => {
                let reader = Connection::open_with_flags(
                    path,
                    plain_libs::rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
                )?;
                super::repositories::media_file::init(&reader)?;
                Some(Mutex::new(reader))
            }
            None => None,
        };
        #[cfg(all(feature = "chat", feature = "library"))]
        _connection.authorizer(Some(|context: plain_libs::rusqlite::hooks::AuthContext<'_>| {
            // Preserve DELETE row callbacks for session-cache revocation: https://sqlite.org/lang_delete.html#the_truncate_optimization
            if context.database_name == Some("main")
                && matches!(
                    context.action,
                    plain_libs::rusqlite::hooks::AuthAction::Delete {
                        table_name: "sessions"
                    }
                )
            {
                plain_libs::rusqlite::hooks::Authorization::Ignore
            } else {
                plain_libs::rusqlite::hooks::Authorization::Allow
            }
        }))?;
        #[cfg(all(feature = "chat", feature = "library"))]
        let session_revision = std::sync::Arc::new(std::sync::atomic::AtomicU64::new(0));
        #[cfg(all(feature = "chat", feature = "library"))]
        let sessions = std::sync::RwLock::new(SessionSnapshot {
            revision: 0,
            activity: Default::default(),
            activity_flushing: false,
            rows: super::repositories::simple::session_snapshot(_connection)?,
        });
        #[cfg(all(feature = "chat", feature = "library"))]
        let media_paths = std::sync::Arc::new(super::media_paths::MediaPaths::new(_connection)?);
        #[cfg(feature = "chat")]
        let peers = {
            let sender = tokio::sync::watch::channel(0u64).0;
            let changes = sender.clone();
            #[cfg(feature = "library")]
            let session_revision = session_revision.clone();
            #[cfg(feature = "library")]
            let media_paths = media_paths.clone();
            _connection.update_hook(Some(move |_, database: &str, table: &str, _| {
                #[cfg(feature = "library")]
                media_paths.changed(database, table);
                #[cfg(feature = "library")]
                if database == "main" && table == "sessions" {
                    session_revision.fetch_add(1, std::sync::atomic::Ordering::AcqRel);
                }
                if database == "main" && table == "peers" {
                    changes.send_modify(|revision| *revision = revision.wrapping_add(1));
                }
            }))?;
            sender
        };
        Ok(Self {
            #[cfg(feature = "library")]
            reader,
            #[cfg(all(feature = "chat", feature = "library"))]
            media_paths,
            #[cfg(feature = "library")]
            clipboard: tokio::sync::watch::channel(()).0,
            #[cfg(feature = "chat")]
            replay: crate::infrastructure::transport::replay::ReplayCache::shared(_connection.path()),
            app_files: Mutex::new(()),
            #[cfg(all(feature = "chat", feature = "library"))]
            sessions,
            #[cfg(all(feature = "chat", feature = "library"))]
            session_revision,
            #[cfg(feature = "chat")]
            peers,
        })
    }
}

#[cfg(all(test, feature = "chat"))]
#[path = "../../../../tests/plain-rs/unit/infrastructure/db/state.rs"]
mod tests;
