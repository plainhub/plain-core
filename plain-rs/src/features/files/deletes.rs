use crate::features::enums::DataType;
use crate::features::files::index_scope::{normalized, under};
use crate::features::media::audio::queue as audio_queue;
use crate::infrastructure::db::{Db, FileKind};
use crate::infrastructure::db::files::{
    catalog_at_paths, path_ranges, sql_error, volume_paths,
};
use crate::infrastructure::error::DomainError;
use crate::infrastructure::error::DomainResult;
use plain_libs::utils::file_path::index_text;
use plain_libs::rusqlite::{params, params_from_iter};
#[derive(Clone, serde::Serialize)]
pub struct Item {
    pub media_type: i32,
    pub id: String,
    pub path: String,
}
pub fn cleanup(db: &Db, items: &[Item], paths: &[String], roots: &[String]) -> DomainResult<()> {
    let selected: std::collections::HashSet<_> = paths.iter().collect();
    if items.iter().any(|item| {
        !matches!(item.media_type, 1 | 2 | 3 | 22 | 24)
            || item.id.is_empty()
            || !selected.contains(&item.path)
    }) {
        return Err(DomainError::Other("invalid deleted media receipt".into()));
    }
    let roots = roots.iter().map(|root| index_text(root)).collect::<Vec<_>>();
    db.audio_transaction(|tx, state| {
        let mut media = typed_ids(items)?;
        let mut scopes = Vec::new();
        let mut bindings = Vec::new();
        if !roots.is_empty() {
            for (id, volume) in volume_paths(tx)? {
                for root in &roots {
                    for (range, args) in path_ranges(&volume, root, "path") {
                        scopes.push(format!("(volume_id=?{range})"));
                        bindings.push(id.clone());
                        bindings.extend(args);
                    }
                }
            }
        }
        let paths: Vec<_> = paths.iter()
            .map(|path| index_text(path))
            .filter(|path| !roots.iter().any(|root| under(path, root)))
            .collect();
        if !paths.is_empty() {
            let encoded = plain_libs::serde_json::to_string(&paths).map_err(sql_error)?;
            let rows = catalog_at_paths(tx, &paths)?;
            if !rows.is_empty() {
                scopes.push("id IN (SELECT value FROM json_each(?))".into());
                bindings.push(plain_libs::serde_json::to_string(&rows.iter().map(|row| &row.id).collect::<Vec<_>>())
                    .map_err(sql_error)?);
            }
            audio_queue::remove_paths_conn(tx, &paths, state, [])?;
            tx.execute("DELETE FROM tag_relations WHERE EXISTS(SELECT 1 FROM tags WHERE id=tag_relations.tag_id AND type=?1) AND target_key IN (SELECT value FROM json_each(?2))",params![DataType::File,encoded])?;
            tx.execute("DELETE FROM image_embeddings WHERE path IN (SELECT value FROM json_each(?1))",[encoded])?;
        }
        for root in &roots {
            let base = root.trim_end_matches('/');
            let prefix = format!("{base}/");
            audio_queue::remove_root_paths_except_conn(tx, root, state, None)?;
            let upper = format!("{base}0");
            tx.execute(DELETE_ROOT_TAGS, params![DataType::File,root,prefix,upper])?;
            tx.execute("DELETE FROM image_embeddings WHERE path=?1 OR (path>=?2 AND path<?3)",params![root,prefix,upper])?;
        }
        if !scopes.is_empty() {
            let scope = scopes.join(" OR ");
            let sql = format!("SELECT id,kind FROM files WHERE ({scope}) AND (
                id IN (SELECT target_key FROM tag_relations)
                OR (kind='IMAGE' AND id IN (SELECT file_id FROM image_embeddings))
                OR (kind IN ('AUDIO','VIDEO') AND id IN (SELECT file_id FROM media_play_history))
                OR (kind='AUDIO' AND (id IN (SELECT file_id FROM audio_queue_items)
                    OR id IN (SELECT file_id FROM audio_playlist_items))))");
            let mut statement = tx.prepare(&sql)?;
            for row in statement.query_map(params_from_iter(&bindings), |row| {
                Ok((row.get(0)?, row.get::<_, FileKind>(1)?.data_type()))
            })? {
                media.push(row?);
            }
            tx.execute(&format!("DELETE FROM files WHERE {scope}"), params_from_iter(&bindings))?;
        }
        remove_identities(tx, &media)
    })
}
pub fn retire_identity(db: &Db, item: &Item) -> DomainResult<()> {
    if !matches!(item.media_type, 1 | 2 | 3 | 22 | 24) || item.id.is_empty() || item.path.is_empty()
    {
        return Err(DomainError::Other("invalid retired media identity".into()));
    }
    db.audio_transaction(|tx, state| {
        if item.media_type == DataType::Audio.kind()
            && state.current_file_id.as_deref() == Some(item.id.as_str())
        {
            state.select("")?;
        }
        remove_identities(tx, &typed_ids(std::slice::from_ref(item))?)?;
        tx.execute(
            "DELETE FROM files WHERE id IN (SELECT file_id FROM file_catalog WHERE data_type=?1 AND id=?2 AND path=?3)",
            params![item.media_type, item.id, item.path],
        )?;
        Ok(())
    })
}

pub(crate) fn scan_candidates(
    db: &Db,
    volume_id: &str,
    root: &std::path::Path,
) -> DomainResult<std::collections::HashMap<String, String>> {
    let root = root.to_str()
        .ok_or_else(|| DomainError::Other("Invalid scan root encoding".into()))?;
    db.with_reader(|conn| {
        let volume: String = conn.query_row(
            "SELECT path FROM volumes WHERE id=?1 AND is_available=1", [volume_id], |row| row.get(0),
        )?;
        let mut candidates = std::collections::HashMap::new();
        for (predicate, args) in path_ranges(&volume, root, "path") {
            let mut statement = conn.prepare_cached(&format!(
                "SELECT id,path FROM files INDEXED BY idx_files_volume_id_path
                 WHERE volume_id=? AND trashed_at IS NULL{predicate}"
            ))?;
            let mut rows = statement.query(params_from_iter(
                std::iter::once(volume_id).chain(args.iter().map(String::as_str))
            ))?;
            while let Some(row) = rows.next()? {
                candidates.insert(row.get(0)?, row.get(1)?);
            }
        }
        Ok(candidates)
    })
}

pub(crate) fn reconcile_scan_batch(
    db: &Db,
    volume_id: &str,
    candidates: &[(String, String)],
    skipped: &[std::path::PathBuf],
) -> DomainResult<Vec<Item>> {
    let skipped = skipped.iter().map(|path| {
        path.to_str().ok_or_else(|| DomainError::Other("Invalid skipped path encoding".into()))?;
        Ok(normalized(path))
    }).collect::<DomainResult<Vec<_>>>()?;
    let encoded = plain_libs::serde_json::to_string(candidates)
        .map_err(|error| DomainError::Other(error.to_string()))?;
    db.audio_transaction(|tx, state| {
        let mut rows = Vec::new();
        let mut statement = tx.prepare_cached(
            "SELECT c.data_type,c.id,c.path FROM json_each(?1) j
             CROSS JOIN file_catalog c ON c.id=j.value->>0 AND c.relative_path=j.value->>1
             WHERE c.volume_id=?2 AND c.is_available=1 AND c.trashed_at IS NULL"
        )?;
        for row in statement.query_map(params![encoded, volume_id], |row| Ok(Item {
            media_type: row.get(0)?, id: row.get(1)?, path: row.get(2)?,
        }))? {
            let row = row?;
            let path = normalized(std::path::Path::new(&row.path));
            if !skipped.iter().any(|skip| under(&path, skip)) {
                rows.push(row);
            }
        }
        if rows.is_empty() { return Ok(Vec::new()); }
        if rows.iter().any(|item| state.current_file_id.as_deref() == Some(item.id.as_str())) {
            state.select("")?;
        }
        remove_identities(tx, &typed_ids(&rows)?)?;
        let encoded = plain_libs::serde_json::to_string(&rows).map_err(|error| DomainError::Other(error.to_string()))?;
        tx.execute("DELETE FROM files WHERE id IN (SELECT value->>'id' FROM json_each(?1))", [&encoded])?;
        let mut removed_paths: Vec<_> = rows.iter().map(|row| row.path.clone()).collect();
        let remaining_paths: std::collections::HashSet<_> = catalog_at_paths(tx, &removed_paths)?
            .into_iter().map(|row| row.path).collect();
        removed_paths.retain(|path| !remaining_paths.contains(path));
        let removed_paths = plain_libs::serde_json::to_string(&removed_paths)
            .map_err(|error| DomainError::Other(error.to_string()))?;
        tx.execute("DELETE FROM tag_relations WHERE EXISTS (SELECT 1 FROM tags WHERE id=tag_relations.tag_id AND type=?2) AND target_key IN (SELECT value FROM json_each(?1))", params![removed_paths, DataType::File])?;
        Ok(rows)
    })
}

fn typed_ids(items: &[Item]) -> DomainResult<Vec<(String, DataType)>> {
    items
        .iter()
        .map(|item| {
            let kind = DataType::from_kind(item.media_type)
                .ok_or_else(|| DomainError::Other("invalid media type in catalog".into()))?;
            Ok((item.id.clone(), kind))
        })
        .collect()
}
fn remove_identities(tx: &plain_libs::rusqlite::Connection, ids: &[(String, DataType)]) -> DomainResult<()> {
    if ids.is_empty() {
        return Ok(());
    }
    let typed_ids = crate::infrastructure::db::json_param(ids)?;
    tx.execute(
        "DELETE FROM tag_relations WHERE (target_key,tag_id) IN (SELECT r.target_key,r.tag_id FROM json_each(?1) j JOIN tag_relations r ON r.target_key=j.value->>0 JOIN tags t ON t.id=r.tag_id AND t.type=j.value->>1)",
        [&typed_ids],
    )?;
    for table in ["audio_queue_items", "audio_playlist_items"] {
        tx.execute(&format!("DELETE FROM {table} WHERE file_id IN (SELECT value->>0 FROM json_each(?1) WHERE value->>1='AUDIO')"), [&typed_ids])?;
    }
    tx.execute("DELETE FROM media_play_history WHERE rowid IN (SELECT h.rowid FROM json_each(?1) j CROSS JOIN media_play_history h ON h.file_id=j.value->>0 AND h.media_type=j.value->>1)", [&typed_ids])?;
    tx.execute("DELETE FROM image_embeddings WHERE file_id IN (SELECT value->>0 FROM json_each(?1) WHERE value->>1='IMAGE')", [&typed_ids])?;
    Ok(())
}

const DELETE_ROOT_TAGS: &str = "DELETE FROM tag_relations
    WHERE (target_key=?2 OR (target_key>=?3 AND target_key<?4))
      AND EXISTS (SELECT 1 FROM tags WHERE id=tag_relations.tag_id AND type=?1)";

#[cfg(test)]
#[path = "../../../../tests/plain-rs/unit/features/files/deletes.rs"]
mod tests;
