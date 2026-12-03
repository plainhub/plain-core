#[cfg(feature = "library")]
mod audit_event;
use plain_libs::rusqlite::{Connection, Transaction, TransactionBehavior};

pub(crate) const VERSION: i32 = 2;

#[cfg(feature = "chat")]
mod app_file;
#[cfg(feature = "library")]
mod archived_conversation;
#[cfg(feature = "library")]
mod audio;
#[cfg(feature = "chat")]
mod bookmark;
#[cfg(feature = "chat")]
mod chat;
#[cfg(feature = "library")]
mod clipboard;
#[cfg(feature = "library")]
mod favorite_folder;
#[cfg(feature = "library")]
mod feeds;
#[cfg(feature = "library")]
mod files;
#[cfg(feature = "library")]
mod image_editor_project;
#[cfg(feature = "library")]
mod image_embedding;
#[cfg(feature = "library")]
mod media_play_history;
#[cfg(feature = "chat")]
mod nearby_device;
#[cfg(feature = "library")]
mod notes;
#[cfg(feature = "chat")]
mod peer;
#[cfg(feature = "library")]
mod pomodoro;
mod replay;
mod scan_history;
#[cfg(feature = "library")]
mod session;
#[cfg(feature = "library")]
mod share;
#[cfg(feature = "library")]
mod tag;
#[cfg(feature = "library")]
mod trashed_sms;

pub(crate) fn init(conn: &Connection) -> plain_libs::rusqlite::Result<()> {
    plain_libs::kv::schema::init(conn)?;
    scan_history::init(conn)?;
    replay::init(conn)?;
    #[cfg(feature = "library")]
    audit_event::init(conn)?;
    #[cfg(feature = "library")]
    archived_conversation::init(conn)?;
    #[cfg(feature = "chat")]
    chat::init(conn)?;
    #[cfg(feature = "library")]
    clipboard::init(conn)?;
    #[cfg(feature = "chat")]
    peer::init(conn)?;
    #[cfg(feature = "chat")]
    nearby_device::init(conn)?;
    #[cfg(feature = "chat")]
    app_file::init(conn)?;
    #[cfg(feature = "chat")]
    bookmark::init(conn)?;
    #[cfg(feature = "library")]
    audio::init(conn)?;
    #[cfg(feature = "library")]
    image_embedding::init(conn)?;
    #[cfg(feature = "library")]
    tag::init(conn)?;
    #[cfg(feature = "library")]
    files::init(conn)?;
    #[cfg(feature = "library")]
    pomodoro::init(conn)?;
    #[cfg(feature = "library")]
    session::init(conn)?;
    #[cfg(feature = "library")]
    share::init(conn)?;
    #[cfg(feature = "library")]
    favorite_folder::init(conn)?;
    #[cfg(feature = "library")]
    #[cfg(feature = "library")]
    image_editor_project::init(conn)?;
    #[cfg(feature = "library")]
    notes::init(conn)?;
    #[cfg(feature = "library")]
    feeds::init(conn)?;
    #[cfg(feature = "library")]
    trashed_sms::init(conn)?;
    #[cfg(feature = "library")]
    media_play_history::init(conn)?;
    let tx = Transaction::new_unchecked(conn, TransactionBehavior::Immediate)?;
    let version: i32 = tx.pragma_query_value(None, "user_version", |row| row.get(0))?;
    if version == 1 {
        let needs_bookmark: bool = tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM sqlite_schema WHERE type='table' AND name='volumes')
                AND NOT EXISTS(SELECT 1 FROM pragma_table_info('volumes') WHERE name='bookmark')",
            [],
            |row| row.get(0),
        )?;
        if needs_bookmark {
            tx.execute_batch(include_str!("../../../../../schema/migrations/002_volume_bookmark.sql"))?;
        }
    }
    if version < VERSION {
        tx.pragma_update(None, "user_version", VERSION)?;
    }
    tx.commit()
}

#[cfg(test)]
#[path = "../../../../../tests/plain-rs/unit/infrastructure/db/schema/mod.rs"]
mod tests;

#[cfg(all(test, feature = "library"))]
#[path = "../../../../../tests/plain-rs/unit/infrastructure/db/schema/upgrade.rs"]
mod upgrade_tests;
