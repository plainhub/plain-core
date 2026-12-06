use crate::infrastructure::db::Db;
use crate::infrastructure::error::DomainResult;

pub fn playlist_cover_candidates(db: &Db, ids: &[String]) -> DomainResult<Vec<Vec<String>>> {
    if ids.is_empty() {
        return Ok(Vec::new());
    }
    Ok(db.with_conn(|conn| crate::infrastructure::db::audio_queue::io::playlist_cover_paths(conn, ids))?)
}

#[cfg(test)]
#[path = "../../../../../tests/plain-rs/unit/features/media/audio/playlist_covers.rs"]
mod tests;
