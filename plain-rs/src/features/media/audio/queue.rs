use crate::infrastructure::db::audio_queue::io;
use crate::infrastructure::error::DomainError;
use crate::infrastructure::db::json_param;
use std::collections::HashSet;

use crate::infrastructure::db::Db;
use crate::infrastructure::db::Playlist;
use crate::infrastructure::db::PlaylistItem;
use crate::infrastructure::db::QueueItem;
use crate::infrastructure::error::DomainResult;
use plain_libs::utils::dbtime::now_iso_millis;
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AudioTrack {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[serde(rename = "mediaId")]
    pub file_id: Option<String>,
    pub title: String,
    pub artist: String,
    pub path: String,
    pub duration_ms: i64,
}

impl AudioTrack {
    pub fn from_path_stem(path: &str) -> Self {
        let path = plain_libs::utils::file_path::normalize_windows(path);
        let title = std::path::Path::new(&path)
            .file_stem()
            .and_then(|n| n.to_str())
            .unwrap_or(&path)
            .to_string();
        Self {
            file_id: None,
            title,
            artist: String::new(),
            path,
            duration_ms: 0,
        }
    }
}

impl From<QueueItem> for AudioTrack {
    fn from(item: QueueItem) -> Self {
        Self {
            file_id: Some(item.file_id),
            title: item.title,
            artist: item.artist,
            path: item.path,
            duration_ms: item.duration_ms,
        }
    }
}

impl From<&QueueItem> for AudioTrack {
    fn from(item: &QueueItem) -> Self {
        item.clone().into()
    }
}

impl From<&PlaylistItem> for AudioTrack {
    fn from(i: &PlaylistItem) -> Self {
        Self {
            file_id: Some(i.file_id.clone()),
            title: i.title.clone(),
            artist: i.artist.clone(),
            path: i.audio_path.clone(),
            duration_ms: i.duration_ms,
        }
    }
}
const PREF_AUDIO_MODE: &str = "audio_play_mode";
pub fn get_audio_current(db: &Db) -> DomainResult<String> {
    db.restore_audio_current()?;
    Ok(db.audio().read(|state| state.playback.path.clone()))
}

pub fn save_audio_current(db: &Db, path: &str) -> DomainResult<()> {
    db.audio_transaction(|tx, state| {
        io::save_current(tx, path, state)?;
        state.select(path)
    })
}
pub fn play_mode(
    prefs: &crate::features::prefs::Prefs,
) -> DomainResult<crate::features::media::audio::play_mode::MediaPlayMode> {
    Ok(prefs
        .get(PREF_AUDIO_MODE)
        .map_err(|e| DomainError::Other(e.to_string()))?
        .unwrap_or(crate::features::media::audio::play_mode::MediaPlayMode::Repeat))
}
pub fn get_audio_mode(prefs: &crate::features::prefs::Prefs) -> DomainResult<String> {
    Ok(play_mode(prefs)?.name().into())
}
pub fn save_audio_mode(prefs: &crate::features::prefs::Prefs, mode: &str) -> DomainResult<bool> {
    let mode = crate::features::media::audio::play_mode::MediaPlayMode::from_name(mode.trim())
        .ok_or_else(|| DomainError::Other("invalid audio play mode".into()))?;
    prefs
        .set(PREF_AUDIO_MODE, mode)
        .map_err(|e| DomainError::Other(e.to_string()))
}

pub fn on_playing(db: &Db, path: &str) -> DomainResult<()> {
    if path.is_empty() {
        return Ok(());
    }
    transaction(db, |c, state| {
        io::save_current(c, path, state)?;
        state.select(path)?;
        record_history_conn(c, path)?;
        Ok(())
    })
}
pub fn enqueue(db: &Db, items: &[AudioTrack], play_next: bool) -> DomainResult<()> {
    enqueue_with_selection(db, items, play_next, false)
}

pub fn enqueue_selecting_if_idle(db: &Db, items: &[AudioTrack]) -> DomainResult<()> {
    enqueue_with_selection(db, items, false, true)
}

fn enqueue_with_selection(
    db: &Db,
    items: &[AudioTrack],
    play_next: bool,
    select_if_idle: bool,
) -> DomainResult<()> {
    if items.is_empty() {
        return Ok(());
    }
    for item in items {
        validate_duration(item.duration_ms)?;
        if item.path.is_empty() {
            return Err(DomainError::Other("empty audio path".into()));
        }
    }
    transaction(db, |c, state| {
        let resolved = io::resolve_tracks(c,items,!play_next)?;
        let mut seen = HashSet::new();
        if play_next {
            let mut queued = io::all_queue_items(c)?;
            let mut incoming: Vec<_> = resolved.into_iter().rev().flatten().filter(|t|seen.insert(t.path.clone()))
                .map(|t| QueueItem{file_id:t.file_id.unwrap(),path:t.path,sort_order:0,title:t.title,artist:t.artist,duration_ms:t.duration_ms}).collect();
            incoming.reverse();
            incoming.extend(queued.drain(..).filter(|q|!seen.contains(&q.path)));
            io::replace_queue_items(c,&incoming)?;
        } else {
            let ids: Vec<_> = resolved.iter().flatten().filter_map(|t|t.file_id.as_ref()).collect();
            let start: i64 = c.query_row("SELECT COALESCE(MAX(sort_order),-1)+1 FROM audio_queue_items",[],|r|r.get(0))?;
            c.execute("INSERT INTO audio_queue_items(file_id,sort_order)
                SELECT j.value,?2+row_number() OVER (ORDER BY min(j.key))-1 FROM json_each(?1) j
                LEFT JOIN audio_queue_items q ON q.file_id=j.value WHERE q.file_id IS NULL GROUP BY j.value",
                plain_libs::rusqlite::params![json_param(&ids)?,start])?;
            if select_if_idle && state.playback.path.is_empty() {
                if let Some(track) = resolved.iter().flatten().next() {
                    io::save_current(c,&track.path,state)?;
                    state.select(&track.path)?;
                }
            }
        }
        Ok(())
    })
}

pub fn remove_queued(db: &Db, file_id: &str) -> DomainResult<bool> {
    transaction(db, |c, state| {
        let removed = c.execute("DELETE FROM audio_queue_items WHERE file_id=?1", [file_id])? > 0;
        if removed && state.current_file_id.as_deref() == Some(file_id) {
            state.select("")?;
        }
        Ok(removed)
    })
}

pub fn reorder_queued(db: &Db, file_ids: &[String]) -> DomainResult<()> {
    transaction(db, |c, _| {
        let mut seen = HashSet::new();
        let exists = c
            .prepare("SELECT file_id FROM audio_queue_items ORDER BY sort_order,file_id")?
            .query_map([], |row| row.get::<_, String>(0))?
            .collect::<plain_libs::rusqlite::Result<Vec<_>>>()?;
        let known = exists.iter().collect::<HashSet<_>>();
        if file_ids.iter().any(|id| !seen.insert(id.clone()) || !known.contains(id))
        {
            return Err(DomainError::Other("invalid queue media IDs".into()));
        }
        let ordered = file_ids
            .iter()
            .cloned()
            .chain(exists.into_iter().filter(|id| !seen.contains(id)));
        c.execute("UPDATE audio_queue_items SET sort_order=j.key FROM json_each(?) j WHERE file_id=j.value",
            [json_param(&ordered.collect::<Vec<_>>())?])?;
        Ok(())
    })
}
pub fn remove_paths(db: &Db, paths: &[String]) -> DomainResult<()> {
    if paths.is_empty() {
        return Ok(());
    }
    transaction(db, |c, state| remove_paths_conn(c, paths, state, []))
}

pub(crate) fn remove_root_paths_except_conn(
    c: &plain_libs::rusqlite::Connection,
    root: &str,
    state: &mut super::state::State,
    retained_ids: Option<&[String]>,
) -> DomainResult<()> {
    use crate::infrastructure::db::files::{path_ranges, volume_paths};
    let base = root.trim_end_matches('/');
    let prefix = format!("{base}/");
    let mut ids = c.prepare("SELECT file_id FROM platform_audio_media WHERE path=?1 OR (path>=?2 AND path<?3)")?
        .query_map(plain_libs::rusqlite::params![root,prefix,format!("{base}0")],|r|r.get(0))?
        .collect::<plain_libs::rusqlite::Result<std::collections::BTreeSet<String>>>()?;
    if retained_ids.is_some() && !io::uses_platform_catalog(c)? {
        for (id, volume) in volume_paths(c)? {
            for (range, args) in path_ranges(&volume, root, "f.path") {
                ids.extend(c.prepare(&format!("SELECT f.id FROM files f INDEXED BY idx_files_volume_id_path
                    JOIN volumes v ON v.id=f.volume_id WHERE f.volume_id=?{range} AND v.is_available=1
                    AND f.kind='AUDIO' AND f.trashed_at IS NULL AND f.missing=0 AND f.indexed=1"))?
                    .query_map(plain_libs::rusqlite::params_from_iter(std::iter::once(&id).chain(&args)), |r|r.get::<_,String>(0))?
                    .collect::<plain_libs::rusqlite::Result<Vec<_>>>()?);
            }
        }
    }
    let retained = retained_ids.unwrap_or_default();
    for id in retained { ids.remove(id); }
    let current = current_catalog_path(c, state)?;
    if (current == root || current.starts_with(&prefix))
        && !state.current_file_id.as_ref().is_some_and(|id| retained.contains(id))
    {
        state.select("")?;
    }
    Ok(io::remove_audio_ids(c, &ids)?)
}

pub(crate) fn remove_paths_conn(
    c: &plain_libs::rusqlite::Connection,
    paths: &[String],
    state: &mut super::state::State,
    deleted: impl IntoIterator<Item=String>,
) -> DomainResult<()> {
    let current = current_catalog_path(c, state)?;
    let mut ids = io::audio_ids_at_paths(c, paths)?;
    ids.extend(deleted);
    io::remove_audio_ids(c, &ids)?;
    if paths.iter().any(|path| *path == current || *path == state.playback.path) {
        state.select("")?;
    }
    Ok(())
}

fn current_catalog_path(
    c: &plain_libs::rusqlite::Connection,
    state: &super::state::State,
) -> DomainResult<String> {
    let path = &state.playback.path;
    let track = if path.is_empty() { None } else { io::audio_by_path(c, path)? };
    Ok(track.map(|track| track.path).unwrap_or_else(|| path.clone()))
}

pub fn replace_queue(
    db: &Db,
    items: &[AudioTrack],
    shuffle: bool,
) -> DomainResult<Option<AudioTrack>> {
    transaction(db, |connection, state| {
        let mut seen = HashSet::new();
        let mut queued = Vec::new();
        for (item,track) in items.iter().zip(io::resolve_tracks(connection,items,false)?) {
            let track = track
                .ok_or_else(|| DomainError::Other("audio track unavailable".into()))?;
            if item
                .file_id
                .as_ref()
                .is_some_and(|id| Some(id) != track.file_id.as_ref())
            {
                return Err(DomainError::Other("audio track identity changed".into()));
            }
            let file_id = track.file_id.unwrap();
            if seen.insert(file_id.clone()) {
                queued.push(QueueItem {
                    file_id,
                    path: track.path,
                    title: track.title,
                    artist: track.artist,
                    duration_ms: track.duration_ms,
                    sort_order: queued.len() as i64,
                });
            }
        }
        if shuffle {
            use rand::seq::SliceRandom;
            queued.shuffle(&mut rand::rng());
        }
        let start = queued.first().map(AudioTrack::from);
        io::replace_queue_items(connection, &queued)?;
        state.select("")?;
        state.select(
            start
                .as_ref()
                .map(|track| track.path.as_str())
                .unwrap_or_default(),
        )?;
        state.current_file_id = start.as_ref().and_then(|track| track.file_id.clone());
        Ok(start)
    })
}

pub fn clear_queue(db: &Db) -> DomainResult<()> {
    transaction(db, |c, state| {
        c.execute("DELETE FROM audio_queue_items", [])?;
        state.select("")
    })
}

pub fn select_next(db: &Db, is_next: bool, shuffle: bool) -> DomainResult<Option<AudioTrack>> {
    transaction(db, |c, state| {
        let items = io::all_queue_items(c)?;
        if items.is_empty() {
            return Ok(None);
        }
        let current = items
            .iter()
            .position(|item| Some(item.file_id.as_str()) == state.current_file_id.as_deref());
        let index = if shuffle {
            use rand::RngExt;
            if items.len() > 1 {
                let selected =
                    rand::rng().random_range(0..items.len() - usize::from(current.is_some()));
                if current.is_some_and(|index| selected >= index) {
                    selected + 1
                } else {
                    selected
                }
            } else {
                0
            }
        } else if is_next {
            current.map(|index| (index + 1) % items.len()).unwrap_or(0)
        } else {
            current
                .map(|index| (index + items.len() - 1) % items.len())
                .unwrap_or(items.len() - 1)
        };
        let track = AudioTrack::from(&items[index]);
        state.current_file_id = track.file_id.clone();
        state.select(&track.path)?;
        Ok(Some(track))
    })
}

pub fn queue_total(db: &Db) -> DomainResult<usize> {
    Ok(db.with_conn(|c| io::queue_count(c))?)
}

pub fn queue_filtered_count(db: &Db, query: &str) -> DomainResult<usize> {
    if query.trim().is_empty() {
        return queue_total(db);
    }
    Ok(crate::infrastructure::db::audio_queue::all_queue_items(db)?
        .into_iter()
        .map(AudioTrack::from)
        .filter(|item| matches_query(item, query))
        .count())
}

pub fn queue_page(db: &Db, offset: i64, limit: i64, query: &str) -> DomainResult<Vec<AudioTrack>> {
    validate_page(offset, limit)?;
    Ok(crate::infrastructure::db::audio_queue::all_queue_items(db)?
        .into_iter()
        .map(AudioTrack::from)
        .filter(|item| matches_query(item, query))
        .skip(offset as usize)
        .take(limit as usize)
        .collect())
}

fn validate_page(offset: i64, limit: i64) -> DomainResult<()> {
    if offset < 0 || limit < 0 {
        return Err(DomainError::Other("invalid pagination".into()));
    }
    Ok(())
}

pub fn matches_query(track: &AudioTrack, query: &str) -> bool {
    matches_fields(track, &plain_libs::utils::search_dsl::parse(query))
}

fn matches_fields(track: &AudioTrack, fields: &[plain_libs::utils::search_dsl::FilterField]) -> bool {
    fields.iter().all(|field| {
        let matched = match field.name.as_str() {
            "ids" => track
                .file_id
                .as_ref()
                .is_some_and(|id| field.value.split(',').any(|value| value == id)),
            "text" => {
                let needle = field.value.to_lowercase();
                [&track.title, &track.artist, &track.path]
                    .iter()
                    .any(|value| value.to_lowercase().contains(&needle))
            }
            _ => return true,
        };
        if matches!(field.op.as_str(), "!=" | "nin" | "NOT") {
            !matched
        } else {
            matched
        }
    })
}

pub fn tracks_by_ids(db: &Db, ids: &[String]) -> DomainResult<Vec<AudioTrack>> {
    let tracks = db.with_conn(|c| io::tracks_by_ids(c,ids))?;
    ids.iter().map(|id| tracks.get(id).cloned().ok_or_else(|| DomainError::Other("audio not found".into()))).collect()
}
pub fn track_by_id(db: &Db, file_id: &str) -> DomainResult<AudioTrack> {
    Ok(tracks_by_ids(db,&[file_id.to_owned()])?.remove(0))
}

pub fn playlists(db: &Db) -> DomainResult<Vec<(Playlist, usize)>> {
    let all = crate::infrastructure::db::audio_queue::all_playlists(db)?;
    let counts = crate::infrastructure::db::audio_queue::playlist_item_counts(db)?;
    Ok(all
        .into_iter()
        .map(|pl| {
            let count = counts.get(&pl.id).copied().unwrap_or(0);
            (pl, count)
        })
        .collect())
}

pub fn playlist_by_id(db: &Db, id: &str) -> DomainResult<Option<Playlist>> {
    Ok(crate::infrastructure::db::audio_queue::playlist_by_id(
        db, id,
    )?)
}

pub fn create_playlist(db: &Db, name: &str) -> DomainResult<Playlist> {
    let now = now_iso_millis();
    let pl = Playlist {
        id: crate::features::record_id::generate(),
        name: name.to_string(),
        created_at: now.clone(),
        updated_at: now,
    };
    crate::infrastructure::db::audio_queue::insert_playlist(db, &pl)?;
    Ok(pl)
}

pub fn rename_playlist(db: &Db, id: &str, name: &str) -> DomainResult<()> {
    transaction(db, |c, _| {
        let mut pl = io::playlist_by_id(c, id)?
            .ok_or_else(|| DomainError::Other("playlist not found".into()))?;
        pl.name = name.into();
        pl.updated_at = now_iso_millis();
        io::update_playlist(c, &pl)?;
        Ok(())
    })
}

pub fn delete_playlist(db: &Db, id: &str) -> DomainResult<()> {
    transaction(db, |c, _| {
        io::delete_playlist(c, id)?;
        io::delete_playlist_items(c, id)?;
        Ok(())
    })
}
pub fn add_playlist_items(db: &Db, playlist_id: &str, items: &[AudioTrack]) -> DomainResult<usize> {
    for item in items {
        validate_duration(item.duration_ms)?;
        if item.path.is_empty() {
            return Err(DomainError::Other("empty audio path".into()));
        }
    }
    transaction(db, |c, _| {
        let mut pl = io::playlist_by_id(c, playlist_id)?
            .ok_or_else(|| DomainError::Other("playlist not found".into()))?;
        let existing = io::playlist_items(c, playlist_id)?;
        let next = existing.last().map(|i| i.sort_order + 1).unwrap_or(0);
        let mut paths: HashSet<String> = existing.into_iter().map(|i| i.audio_path).collect();
        let now = now_iso_millis();
        let rows: Vec<_> = io::resolve_tracks(c,items,false)?.into_iter().flatten()
            .filter(|t| paths.insert(t.path.clone())).map(|t| (crate::features::record_id::generate(),t.file_id.unwrap())).collect();
        let added = c.execute("INSERT INTO audio_playlist_items(id,playlist_id,file_id,sort_order,added_at)
            SELECT value->>0,?2,value->>1,?3+key,?4 FROM json_each(?1)",
            plain_libs::rusqlite::params![json_param(&rows)?,playlist_id,next,now])?;
        pl.updated_at = now;
        io::update_playlist(c, &pl)?;
        Ok(added)
    })
}

pub fn remove_playlist_item(db: &Db, playlist_id: &str, path: &str) -> DomainResult<()> {
    transaction(db, |c, _| {
        io::remove_playlist_item(c, playlist_id, path)?;
        if let Some(mut pl) = io::playlist_by_id(c, playlist_id)? {
            pl.updated_at = now_iso_millis();
            io::update_playlist(c, &pl)?;
        }
        Ok(())
    })
}

pub fn playlist_items_page(
    db: &Db,
    playlist_id: &str,
    offset: i64,
    limit: i64,
    query: &str,
) -> DomainResult<Vec<AudioTrack>> {
    Ok(
        playlist_item_records_page(db, playlist_id, offset, limit, query)?
            .iter()
            .map(AudioTrack::from)
            .collect(),
    )
}

pub fn playlist_item_count(db: &Db, playlist_id: &str) -> DomainResult<usize> {
    Ok(crate::infrastructure::db::audio_queue::playlist_count(
        db,
        playlist_id,
    )?)
}

pub fn playlist_filtered_count(db: &Db, playlist_id: &str, query: &str) -> DomainResult<usize> {
    Ok(
        crate::infrastructure::db::audio_queue::playlist_items(db, playlist_id)?
            .iter()
            .filter(|item| matches_query(&AudioTrack::from(*item), query))
            .count(),
    )
}

pub fn remove_playlist_query(db: &Db, playlist_id: &str, query: &str) -> DomainResult<usize> {
    let fields = plain_libs::utils::search_dsl::parse(query);
    let explicit_all = query.trim() == "all:true";
    let valid_filter = !fields.is_empty()
        && fields.iter().all(|field| match (field.name.as_str(), field.op.as_str()) {
            ("text", "=" | "" | "!=") => !field.value.trim().is_empty(),
            ("ids", "=" | "!=") => field.value.split(',').all(|id| !id.trim().is_empty()),
            _ => false,
        });
    if !explicit_all && !valid_filter {
        return Err(crate::features::media::audio::error::AudioQueueErrorCode::BulkQueryRequired.into());
    }
    transaction(db, |c, _| {
        let ids: Vec<_> = io::playlist_items(c,playlist_id)?.into_iter()
            .filter(|row| explicit_all || matches_fields(&AudioTrack::from(row),&fields)).map(|row|row.file_id).collect();
        let count = c.execute("DELETE FROM audio_playlist_items WHERE playlist_id=?1 AND file_id IN (SELECT value FROM json_each(?2))",
            plain_libs::rusqlite::params![playlist_id,json_param(&ids)?])?;
        if count > 0 {
            c.execute(
                "UPDATE audio_playlists SET updated_at=?1 WHERE id=?2",
                plain_libs::rusqlite::params![now_iso_millis(), playlist_id],
            )?;
        }
        Ok(count)
    })
}
fn transaction<T>(
    db: &Db,
    operation: impl FnOnce(&plain_libs::rusqlite::Connection, &mut super::state::State) -> DomainResult<T>,
) -> DomainResult<T> {
    db.audio_transaction(|tx, state| operation(tx, state))
}
fn validate_duration(value: i64) -> DomainResult<()> {
    if value < 0 {
        return Err(DomainError::Other("negative duration".into()));
    }
    Ok(())
}
pub(crate) fn record_history_conn(c: &plain_libs::rusqlite::Connection, path: &str) -> DomainResult<()> {
    let file_id = io::audio_id_for_path(c, path)?;
    let Some(file_id) = file_id else {
        return Ok(());
    };
    crate::infrastructure::db::media_play_history::record_play(
        c,
        crate::features::enums::DataType::Audio,
        &file_id,
        0,
    )?;
    Ok(())
}

#[cfg(test)]
#[path = "../../../../../tests/plain-rs/unit/features/media/audio/queue.rs"]
mod tests;

pub fn playlist_item_records_page(
    db: &Db,
    playlist_id: &str,
    offset: i64,
    limit: i64,
    text: &str,
) -> DomainResult<Vec<PlaylistItem>> {
    if offset < 0 || limit < 0 {
        return Err(DomainError::Other("invalid pagination".into()));
    }
    Ok(
        crate::infrastructure::db::audio_queue::playlist_items(db, playlist_id)?
            .into_iter()
            .filter(|item| matches_query(&AudioTrack::from(item), text))
            .skip(offset as usize)
            .take(limit as usize)
            .collect(),
    )
}

pub fn sorted_playlist_item_records_page(
    db: &Db,
    playlist_id: &str,
    offset: i64,
    limit: i64,
    text: &str,
    sort_by: crate::features::prefs::settings::AudioSortBy,
) -> DomainResult<Vec<PlaylistItem>> {
    validate_page(offset, limit)?;
    use crate::infrastructure::db::audio_queue::sorted_playlist_items_page;
    let fields = plain_libs::utils::search_dsl::parse(text);
    if fields.is_empty() || limit == 0 {
        return Ok(sorted_playlist_items_page(db, playlist_id, offset, limit, sort_by)?);
    }
    Ok(sorted_playlist_items_page(db, playlist_id, 0, -1, sort_by)?
        .into_iter()
        .filter(|item| matches_fields(&AudioTrack::from(item), &fields))
        .skip(offset as usize)
        .take(limit as usize)
        .collect())
}

pub fn remove_playlist_items(db: &Db, playlist_id: &str, paths: &[String]) -> DomainResult<()> {
    transaction(db, |c, _| {
        let ids = io::audio_ids_for_paths(c,paths)?;
        c.execute("DELETE FROM audio_playlist_items WHERE playlist_id=?1 AND file_id IN (SELECT value FROM json_each(?2))",
            plain_libs::rusqlite::params![playlist_id,json_param(&ids)?])?;
        if let Some(mut pl) = io::playlist_by_id(c, playlist_id)? {
            pl.updated_at = now_iso_millis();
            io::update_playlist(c, &pl)?;
        }
        Ok(())
    })
}
pub fn move_queued(db: &Db, from: i32, to: i32) -> DomainResult<()> {
    transaction(db, |c, _| {
        let mut items = io::all_queue_items(c)?;
        if from < 0 || to < 0 || from as usize >= items.len() || to as usize >= items.len() {
            return Err(DomainError::Other("invalid queue index".into()));
        }
        let item = items.remove(from as usize);
        items.insert(to as usize, item);
        for (i, item) in items.iter_mut().enumerate() {
            item.sort_order = i as i64;
        }
        io::replace_queue_items(c, &items)?;
        Ok(())
    })
}
pub fn track_by_path_conn(
    conn: &plain_libs::rusqlite::Connection,
    path: &str,
) -> plain_libs::rusqlite::Result<Option<AudioTrack>> {
    io::audio_by_path(conn, path)
}

pub fn selection_ids(query: &str) -> DomainResult<Option<Vec<String>>> {
    let fields = plain_libs::utils::search_dsl::parse(query);
    if fields.len() != 1 || fields[0].name != "ids" || fields[0].op != "=" {
        return Ok(None);
    }
    let ids = fields[0]
        .value
        .split(',')
        .map(str::to_owned)
        .collect::<Vec<_>>();
    if ids.iter().any(|id| id.trim().is_empty()) {
        return Err(crate::infrastructure::error::DomainError::Other(
            "media IDs required".into(),
        ));
    }
    Ok(Some(ids))
}
