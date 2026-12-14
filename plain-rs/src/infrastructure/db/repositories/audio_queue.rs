use crate::infrastructure::db::Db;
pub use crate::infrastructure::db::models::audio_queue::HISTORY_KEEP;
pub use crate::infrastructure::db::models::audio_queue::Playlist;
pub use crate::infrastructure::db::models::audio_queue::PlaylistItem;
pub use crate::infrastructure::db::models::audio_queue::QueueItem;
use plain_libs::rusqlite::{Connection, OptionalExtension, params};

pub(crate) mod io {
    use super::*;
    use crate::features::enums::DataType;
    use crate::features::media::audio::queue::AudioTrack;
    use crate::infrastructure::db::files::{catalog_at_paths, sql_error};
    use std::collections::{BTreeSet,HashMap};
    use crate::infrastructure::db::json_param;

    pub(crate) fn uses_platform_catalog(c: &Connection) -> plain_libs::rusqlite::Result<bool> {
        c.query_row("SELECT EXISTS(SELECT 1 FROM platform_audio_catalog)", [], |r|r.get(0))
    }

    pub(crate) fn audio_ids_at_paths(c: &Connection, paths: &[String]) -> plain_libs::rusqlite::Result<BTreeSet<String>> {
        if paths.is_empty() {
            return Ok(BTreeSet::new());
        }
        let mut ids = c.prepare_cached(
            "SELECT m.file_id FROM json_each(?1) AS requested
             CROSS JOIN platform_audio_media AS m ON m.path=requested.value",
        )?.query_map([json_param(paths)?], |row| row.get(0))?
            .collect::<plain_libs::rusqlite::Result<BTreeSet<_>>>()?;
        if !uses_platform_catalog(c)? {
            ids.extend(catalog_at_paths(c, paths)?.into_iter()
                .filter(|row| row.data_type == DataType::Audio.kind() && row.available && row.indexed && !row.missing && !row.trashed)
                .map(|row| row.id));
        }
        Ok(ids)
    }

    fn aliases(c: &Connection, paths: &[String]) -> plain_libs::rusqlite::Result<Vec<(String,String)>> {
        let sql = member_audio_rows("platform_audio_aliases", "file_id", "member.path,member.file_id", "member.path IN (SELECT value FROM json_each(?1))");
        c.prepare_cached(&sql)?
            .query_map([json_param(paths)?], |r|Ok((r.get(0)?,r.get(1)?)))?.collect()
    }

    pub fn audio_ids_for_paths(c: &Connection, paths: &[String]) -> plain_libs::rusqlite::Result<BTreeSet<String>> {
        let mut ids = audio_ids_at_paths(c,paths)?;
        ids.extend(aliases(c,paths)?.into_iter().map(|(_,id)|id));
        Ok(ids)
    }

    fn audio_ids_json(c: &Connection, paths: &[String]) -> plain_libs::rusqlite::Result<String> {
        plain_libs::serde_json::to_string(&audio_ids_at_paths(c, paths)?).map_err(sql_error)
    }

    pub fn audio_id_for_path(c: &Connection, path: &str) -> plain_libs::rusqlite::Result<Option<String>> {
        Ok(audio_ids_for_paths(c, &[path.to_owned()])?.into_iter().next())
    }

    fn track_row(row: &plain_libs::rusqlite::Row<'_>) -> plain_libs::rusqlite::Result<AudioTrack> {
        Ok(AudioTrack {
            file_id: Some(row.get(4)?),
            path: row.get(0)?,
            title: row.get(1)?,
            artist: row.get(2)?,
            duration_ms: row.get(3)?,
        })
    }

    pub fn tracks_by_ids(c: &Connection, ids: &[String]) -> plain_libs::rusqlite::Result<HashMap<String,AudioTrack>> {
        let sql = member_audio_rows("json_each(?1)", "value", "m.path,m.title,m.artist,m.duration_ms,m.file_id", "1");
        c.prepare_cached(&sql)?
            .query_map([json_param(ids)?], |r| Ok((r.get(4)?,track_row(r)?)))?.collect()
    }

    pub fn resolve_tracks(c: &Connection, items: &[AudioTrack], by_id: bool) -> plain_libs::rusqlite::Result<Vec<Option<AudioTrack>>> {
        let paths: Vec<_> = items.iter().map(|i| i.path.clone()).collect();
        let mut ids = audio_ids_at_paths(c,&paths)?;
        let aliases = aliases(c,&paths)?;
        ids.extend(aliases.iter().map(|(_,id)|id.clone()));
        if by_id { ids.extend(items.iter().filter_map(|i|i.file_id.clone())); }
        let ids: Vec<_> = ids.into_iter().collect();
        let tracks = tracks_by_ids(c,&ids)?;
        let mut by_path = HashMap::new();
        for id in &ids {
            if let Some(t) = tracks.get(id) { by_path.entry(t.path.as_str()).or_insert(t); }
        }
        for (path,id) in &aliases {
            if let Some(t) = tracks.get(id) {
                by_path.entry(path.as_str()).and_modify(|old| { if t.file_id < old.file_id { *old=t; } }).or_insert(t);
            }
        }
        Ok(items.iter().map(|i| {
            if by_id && let Some(id)=&i.file_id { return tracks.get(id).cloned(); }
            by_path.get(i.path.as_str()).copied().cloned()
        }).collect())
    }

    pub fn audio_by_path(c: &Connection, path: &str) -> plain_libs::rusqlite::Result<Option<AudioTrack>> {
        Ok(resolve_tracks(c,&[AudioTrack::from_path_stem(path)],false)?.pop().flatten())
    }

    pub fn save_current(
        c: &Connection,
        path: &str,
        state: &mut crate::features::media::audio::state::State,
    ) -> plain_libs::rusqlite::Result<()> {
        state.current_file_id = audio_id_for_path(c, path)?;
        Ok(())
    }
    fn queue_row(r: &plain_libs::rusqlite::Row<'_>) -> plain_libs::rusqlite::Result<QueueItem> {
        Ok(QueueItem {
            file_id: r.get(5)?,
            path: r.get(0)?,
            sort_order: r.get(1)?,
            title: r.get(2)?,
            artist: r.get(3)?,
            duration_ms: r.get(4)?,
        })
    }
    const QUEUE_COLUMNS: &str = "m.path,member.sort_order,m.title,m.artist,m.duration_ms,member.file_id AS file_id";
    const PLAYLIST_COLUMNS: &str =
        "member.id,member.playlist_id,m.path,m.title,m.artist,m.duration_ms,member.sort_order,member.added_at,member.file_id,m.size_bytes,m.updated_at";

    fn member_audio_rows(table: &'static str, key: &'static str, columns: &'static str, membership: &'static str) -> String {
        format!(
            "SELECT {columns} FROM {table} AS member
             CROSS JOIN platform_audio_media AS m ON m.file_id=member.{key}
             WHERE {membership}
             UNION ALL
             SELECT {columns} FROM {table} AS member
             CROSS JOIN file_catalog AS m ON m.file_id=member.{key}
             WHERE {membership} AND m.kind='AUDIO' AND m.trashed_at IS NULL AND m.missing=0 AND m.is_available=1 AND m.indexed=1
               AND NOT EXISTS (SELECT 1 FROM platform_audio_catalog)"
        )
    }

    pub fn all_queue_items(c: &Connection) -> plain_libs::rusqlite::Result<Vec<QueueItem>> {
        let sql = member_audio_rows("audio_queue_items", "file_id", QUEUE_COLUMNS, "1");
        c.prepare_cached(&format!("{sql} ORDER BY sort_order,file_id"))?.query_map([],queue_row)?.collect()
    }

    pub fn queue_count(c: &Connection) -> plain_libs::rusqlite::Result<usize> {
        let sql = member_audio_rows("audio_queue_items", "file_id", "member.file_id", "1");
        c.query_row(&format!("SELECT COUNT(*) FROM ({sql})"), [], |row| {
            crate::infrastructure::db::read_count(row, 0)
        })
    }
    pub fn queue_item_by_path(c: &Connection, path: &str) -> plain_libs::rusqlite::Result<Option<QueueItem>> {
        let mut by_id = c.prepare_cached(
            "SELECT m.path,q.sort_order,m.title,m.artist,m.duration_ms,q.file_id
             FROM audio_queue_items q JOIN audio_media m USING(file_id) WHERE q.file_id=?1 AND m.path=?2",
        )?;
        for id in audio_ids_at_paths(c, &[path.to_owned()])? {
            if let Some(item) = by_id.query_row(params![id, path], queue_row).optional()? {
                return Ok(Some(item));
            }
        }
        Ok(None)
    }
    pub fn replace_queue_items(c: &Connection, items: &[QueueItem]) -> plain_libs::rusqlite::Result<()> {
        c.execute("DELETE FROM audio_queue_items", [])?;
        let ids: Vec<_> = items.iter().map(|i| &i.file_id).collect();
        c.execute("INSERT INTO audio_queue_items(file_id,sort_order) SELECT value,key FROM json_each(?)",[json_param(&ids)?])?;
        Ok(())
    }
    pub fn remove_queue_item(c: &Connection, path: &str) -> plain_libs::rusqlite::Result<()> {
        remove_queue_paths(c, &[path.to_owned()])
    }
    fn playlist_row(r: &plain_libs::rusqlite::Row<'_>) -> plain_libs::rusqlite::Result<Playlist> {
        Ok(Playlist {
            id: r.get(0)?,
            name: r.get(1)?,
            created_at: r.get(2)?,
            updated_at: r.get(3)?,
        })
    }
    pub fn all_playlists(c: &Connection) -> plain_libs::rusqlite::Result<Vec<Playlist>> {
        c.prepare("SELECT id,name,created_at,updated_at FROM audio_playlists ORDER BY updated_at DESC,rowid DESC")?.query_map([],playlist_row)?.collect()
    }
    pub fn playlist_by_id(c: &Connection, id: &str) -> plain_libs::rusqlite::Result<Option<Playlist>> {
        c.query_row(
            "SELECT id,name,created_at,updated_at FROM audio_playlists WHERE id=?",
            [id],
            playlist_row,
        )
        .optional()
    }
    pub fn insert_playlist(c: &Connection, p: &Playlist) -> plain_libs::rusqlite::Result<()> {
        c.execute(
            "INSERT INTO audio_playlists (id,name,created_at,updated_at) VALUES (?1,?2,?3,?4)",
            params![p.id, p.name, p.created_at, p.updated_at],
        )?;
        Ok(())
    }
    pub fn update_playlist(c: &Connection, p: &Playlist) -> plain_libs::rusqlite::Result<()> {
        c.execute(
            "UPDATE audio_playlists SET name=?1,updated_at=?2 WHERE id=?3",
            params![p.name, p.updated_at, p.id],
        )?;
        Ok(())
    }
    pub fn delete_playlist(c: &Connection, id: &str) -> plain_libs::rusqlite::Result<()> {
        c.execute("DELETE FROM audio_playlists WHERE id=?", [id])?;
        Ok(())
    }
    fn item_row(r: &plain_libs::rusqlite::Row<'_>) -> plain_libs::rusqlite::Result<PlaylistItem> {
        Ok(PlaylistItem {
            id: r.get(0)?,
            playlist_id: r.get(1)?,
            audio_path: r.get(2)?,
            title: r.get(3)?,
            artist: r.get(4)?,
            duration_ms: r.get(5)?,
            sort_order: r.get(6)?,
            added_at: r.get(7)?,
            file_id: r.get(8)?,
        })
    }
    pub fn playlist_items(c: &Connection, id: &str) -> plain_libs::rusqlite::Result<Vec<PlaylistItem>> {
        playlist_items_page(c, id, 0, -1)
    }
    pub fn playlist_count(c: &Connection, id: &str) -> plain_libs::rusqlite::Result<usize> {
        let sql = member_audio_rows("audio_playlist_items", "file_id", "member.file_id", "member.playlist_id=?1");
        c.query_row(
            &format!("SELECT COUNT(*) FROM ({sql})"),
            [id],
            |r| crate::infrastructure::db::read_count(r, 0),
        )
    }
    pub fn playlist_position(
        c: &Connection,
        id: &str,
        path: &str,
    ) -> plain_libs::rusqlite::Result<Option<i64>> {
        let Some(file_id) = audio_id_for_path(c, path)? else { return Ok(None); };
        let order: Option<i64> = c.query_row(
            "SELECT sort_order FROM audio_playlist_items WHERE playlist_id=?1 AND file_id=?2",
            params![id, file_id], |row| row.get(0),
        ).optional()?;
        order.map(|order| c.query_row(
            "SELECT COUNT(*) FROM audio_playlist_items WHERE playlist_id=?1 AND sort_order<?2",
            params![id, order], |row| row.get(0),
        )).transpose()
    }
    pub fn playlist_items_page(
        c: &Connection,
        id: &str,
        offset: i64,
        limit: i64,
    ) -> plain_libs::rusqlite::Result<Vec<PlaylistItem>> {
        playlist_items_ordered(c, id, offset, limit, "sort_order,id")
    }

    pub(super) fn playlist_items_ordered(
        c: &Connection,
        id: &str,
        offset: i64,
        limit: i64,
        order: &'static str,
    ) -> plain_libs::rusqlite::Result<Vec<PlaylistItem>> {
        let sql = member_audio_rows("audio_playlist_items", "file_id", PLAYLIST_COLUMNS, "member.playlist_id=?1");
        c.prepare_cached(&format!("SELECT * FROM ({sql}) ORDER BY {order} LIMIT ?2 OFFSET ?3"))?
            .query_map(params![id,limit,offset],item_row)?.collect()
    }
    pub fn playlist_cover_paths(c: &Connection, ids: &[String]) -> plain_libs::rusqlite::Result<Vec<Vec<String>>> {
        let filter = "member.playlist_id IN (SELECT value FROM json_each(?1))";
        let columns = "member.playlist_id AS list_id,m.path,member.sort_order AS position,member.id AS item_id";
        let rows = if uses_platform_catalog(c)? {
            format!("SELECT {columns} FROM audio_playlist_items member CROSS JOIN platform_audio_media m ON m.file_id=member.file_id WHERE {filter}")
        } else {
            member_audio_rows("audio_playlist_items","file_id",columns,filter)
        };
        let mut stmt = c.prepare(&format!("{rows} ORDER BY list_id,position,item_id"))?;
        let mut paths=HashMap::<String,Vec<String>>::new();
        for pair in stmt.query_map([json_param(ids)?],|r|Ok((r.get(0)?,r.get(1)?)))? {
            let (id,path)=pair?;
            paths.entry(id).or_default().push(path);
        }
        Ok(ids.iter().map(|id|paths.get(id).cloned().unwrap_or_default()).collect())
    }
    pub fn all_playlist_items(c: &Connection) -> plain_libs::rusqlite::Result<Vec<PlaylistItem>> {
        let sql = member_audio_rows("audio_playlist_items", "file_id", PLAYLIST_COLUMNS, "1");
        c.prepare_cached(&sql)?.query_map([],item_row)?.collect()
    }
    pub fn insert_playlist_item(c: &Connection, p: &PlaylistItem) -> plain_libs::rusqlite::Result<()> {
        let ids = plain_libs::serde_json::to_string(&audio_ids_for_paths(c, std::slice::from_ref(&p.audio_path))?)
            .map_err(sql_error)?;
        c.execute("INSERT INTO audio_playlist_items (id,playlist_id,file_id,sort_order,added_at)
                   SELECT ?1,?2,value,?3,?4 FROM json_each(?5)",
                   params![p.id,p.playlist_id,p.sort_order,p.added_at,ids])?;
        Ok(())
    }
    pub fn delete_playlist_items(c: &Connection, id: &str) -> plain_libs::rusqlite::Result<()> {
        c.execute("DELETE FROM audio_playlist_items WHERE playlist_id=?", [id])?;
        Ok(())
    }
    pub fn remove_playlist_item(c: &Connection, id: &str, path: &str) -> plain_libs::rusqlite::Result<()> {
        let ids = plain_libs::serde_json::to_string(&audio_ids_for_paths(c, &[path.to_owned()])?)
            .map_err(sql_error)?;
        c.execute("DELETE FROM audio_playlist_items WHERE playlist_id=?1 AND file_id IN (SELECT value FROM json_each(?2))",
            params![id, ids])?;
        Ok(())
    }
    pub fn playlist_item_counts(
        c: &Connection,
    ) -> plain_libs::rusqlite::Result<std::collections::HashMap<String, usize>> {
        let sql = member_audio_rows("audio_playlist_items", "file_id", "member.playlist_id", "1");
        c.prepare_cached(&format!("SELECT playlist_id,COUNT(*) FROM ({sql}) GROUP BY playlist_id"))?
            .query_map([], |r| Ok((r.get(0)?, crate::infrastructure::db::read_count(r, 1)?)))?
            .collect()
    }
    const REMOVE_PLAYLIST_ITEMS: &str = "DELETE FROM audio_playlist_items WHERE file_id IN (SELECT value FROM json_each(?1))";
    const REMOVE_HISTORY: &str = "DELETE FROM media_play_history WHERE rowid IN (SELECT h.rowid FROM json_each(?) j CROSS JOIN media_play_history h ON h.file_id=j.value WHERE h.media_type='AUDIO')";
    const REMOVE_QUEUE_ITEMS: &str = "DELETE FROM audio_queue_items WHERE file_id IN (SELECT value FROM json_each(?1))";

    pub fn remove_playlist_items_by_paths(
        c: &Connection,
        paths: &[String],
    ) -> plain_libs::rusqlite::Result<()> {
        c.execute(REMOVE_PLAYLIST_ITEMS, [audio_ids_json(c, paths)?])?;
        Ok(())
    }
    pub fn remove_history(c: &Connection, paths: &[String]) -> plain_libs::rusqlite::Result<()> {
        c.execute(REMOVE_HISTORY, [audio_ids_json(c, paths)?])?;
        Ok(())
    }
    pub fn remove_queue_paths(c: &Connection, paths: &[String]) -> plain_libs::rusqlite::Result<()> {
        c.execute(REMOVE_QUEUE_ITEMS, [audio_ids_json(c, paths)?])?;
        Ok(())
    }

    pub fn remove_audio_ids(c: &Connection, ids: &BTreeSet<String>) -> plain_libs::rusqlite::Result<()> {
        if ids.is_empty() { return Ok(()); }
        let ids = json_param(ids)?;
        for sql in [REMOVE_QUEUE_ITEMS, REMOVE_HISTORY, REMOVE_PLAYLIST_ITEMS] {
            c.execute(sql, [&ids])?;
        }
        Ok(())
    }
}

pub fn all_queue_items(db: &Db) -> plain_libs::rusqlite::Result<Vec<QueueItem>> {
    db.with_conn(|c| io::all_queue_items(c))
}
pub fn queue_item_by_path(db: &Db, path: &str) -> plain_libs::rusqlite::Result<Option<QueueItem>> {
    db.with_conn(|c| io::queue_item_by_path(c, path))
}
pub fn replace_queue_items(db: &Db, items: &[QueueItem]) -> plain_libs::rusqlite::Result<()> {
    db.with_conn(|c| {
        let tx = c.unchecked_transaction()?;
        io::replace_queue_items(&tx, items)?;
        tx.commit()
    })
}
pub fn remove_queue_item(db: &Db, path: &str) -> plain_libs::rusqlite::Result<()> {
    db.with_conn(|c| io::remove_queue_item(c, path))
}
pub fn all_playlists(db: &Db) -> plain_libs::rusqlite::Result<Vec<Playlist>> {
    db.with_conn(|c| io::all_playlists(c))
}
pub fn playlist_by_id(db: &Db, id: &str) -> plain_libs::rusqlite::Result<Option<Playlist>> {
    db.with_conn(|c| io::playlist_by_id(c, id))
}
pub fn insert_playlist(db: &Db, p: &Playlist) -> plain_libs::rusqlite::Result<()> {
    db.with_conn(|c| io::insert_playlist(c, p))
}
pub fn update_playlist(db: &Db, p: &Playlist) -> plain_libs::rusqlite::Result<()> {
    db.with_conn(|c| io::update_playlist(c, p))
}
pub fn delete_playlist(db: &Db, id: &str) -> plain_libs::rusqlite::Result<()> {
    db.with_conn(|c| io::delete_playlist(c, id))
}
pub fn playlist_items(db: &Db, id: &str) -> plain_libs::rusqlite::Result<Vec<PlaylistItem>> {
    db.with_conn(|c| io::playlist_items(c, id))
}
pub fn all_playlist_items(db: &Db) -> plain_libs::rusqlite::Result<Vec<PlaylistItem>> {
    db.with_conn(|c| io::all_playlist_items(c))
}
pub fn insert_playlist_item(db: &Db, p: &PlaylistItem) -> plain_libs::rusqlite::Result<()> {
    db.with_conn(|c| io::insert_playlist_item(c, p))
}
pub fn delete_playlist_items(db: &Db, id: &str) -> plain_libs::rusqlite::Result<()> {
    db.with_conn(|c| io::delete_playlist_items(c, id))
}
pub fn remove_playlist_item(db: &Db, id: &str, path: &str) -> plain_libs::rusqlite::Result<()> {
    db.with_conn(|c| io::remove_playlist_item(c, id, path))
}
pub fn playlist_item_counts(db: &Db) -> plain_libs::rusqlite::Result<std::collections::HashMap<String, usize>> {
    db.with_conn(|c| io::playlist_item_counts(c))
}
pub fn remove_playlist_items_by_paths(db: &Db, paths: &[String]) -> plain_libs::rusqlite::Result<()> {
    db.with_conn(|c| io::remove_playlist_items_by_paths(c, paths))
}
pub fn remove_history(db: &Db, paths: &[String]) -> plain_libs::rusqlite::Result<()> {
    db.with_conn(|c| io::remove_history(c, paths))
}
pub fn remove_queue_paths(db: &Db, paths: &[String]) -> plain_libs::rusqlite::Result<()> {
    db.with_conn(|c| io::remove_queue_paths(c, paths))
}
pub fn playlist_count(db: &Db, id: &str) -> plain_libs::rusqlite::Result<usize> {
    db.with_conn(|c| io::playlist_count(c, id))
}
pub fn playlist_position(db: &Db, id: &str, path: &str) -> plain_libs::rusqlite::Result<Option<i64>> {
    db.with_conn(|c| io::playlist_position(c, id, path))
}
pub fn playlist_items_page(
    db: &Db,
    id: &str,
    offset: i64,
    limit: i64,
) -> plain_libs::rusqlite::Result<Vec<PlaylistItem>> {
    db.with_conn(|c| io::playlist_items_page(c, id, offset, limit))
}

#[cfg(test)]
#[path = "../../../../../tests/plain-rs/unit/infrastructure/db/repositories/audio_queue.rs"]
mod tests;

pub(crate) fn sorted_playlist_items_page(
    db: &Db,
    id: &str,
    offset: i64,
    limit: i64,
    sort_by: crate::features::prefs::settings::AudioSortBy,
) -> plain_libs::rusqlite::Result<Vec<PlaylistItem>> {
    let order = crate::infrastructure::db::files::media_order_sql(sort_by.into());
    db.with_conn(|c| io::playlist_items_ordered(c, id, offset, limit, order))
}
