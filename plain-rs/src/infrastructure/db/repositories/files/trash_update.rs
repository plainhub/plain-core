use super::{
    FileKind, PathChange, locate, path_ranges, path_text, relative_path, sql_error, volume_paths, volume_prefix,
};
use crate::features::enums::DataType;
use plain_libs::rusqlite::{Connection, OptionalExtension, Result, params, params_from_iter};
use plain_libs::utils::file_path::index_text;
use std::path::Path;

const MOVED: &str = "WITH moved AS MATERIALIZED (
    SELECT id,path AS old_path,?3 AS new_path FROM files
    WHERE volume_id=?1 AND path=?2 AND missing=0
    UNION ALL
    SELECT id,path,?3||substr(path,length(?2)+1) FROM files
    WHERE volume_id=?1 AND path>=?4 AND path<?5 AND missing=0
)";

pub(super) fn update_directory(
    conn: &Connection,
    source: &str,
    destination: &str,
    change: PathChange,
) -> Result<Option<Vec<FileKind>>> {
    let target = locate(destination)?;
    if !std::fs::symlink_metadata(&target.path).map_err(sql_error)?.is_dir() {
        return Ok(None);
    }
    if matches!(change, PathChange::Move) && locate(source)?.volume != target.volume {
        return Ok(None);
    }
    let source_key = index_text(source);
    let source = source_key.as_str();
    let root = &target.volume.path;
    let volume = path_text(root)?;
    let Some(id): Option<String> = conn
        .query_row(
            "SELECT id FROM volumes WHERE identity=?1 AND path=?2 AND is_available=1",
            params![target.volume.identity, volume],
            |row| row.get(0),
        )
        .optional()?
    else {
        return Ok(None);
    };
    let Ok(source_relative) = Path::new(source).strip_prefix(root) else {
        return Ok(None);
    };
    if source_relative.as_os_str().is_empty() || target.path.starts_with(source) {
        return Ok(None);
    }
    #[cfg(target_os = "linux")]
    if plain_libs::platform::volumes::linux::mounts()
        .map_err(|error| sql_error(error.into_boxed_dyn_error()))?
        .iter()
        .any(|mount| mount.path.starts_with(source) || mount.path.starts_with(&target.path))
    {
        return Ok(None);
    }
    for (other_id, other_root) in volume_paths(conn)? {
        if other_id == id {
            continue;
        }
        for (range, arguments) in path_ranges(&other_root, source, "path") {
            let live: bool = conn.query_row(
                &format!(
                    "SELECT EXISTS(SELECT 1 FROM files WHERE volume_id=? AND missing=0{range})"
                ),
                params_from_iter(std::iter::once(&other_id).chain(arguments.iter())),
                |row| row.get(0),
            )?;
            if live {
                return Ok(None);
            }
        }
    }

    let old = relative_path(source_relative)?;
    let new = relative_path(target.path.strip_prefix(root).map_err(sql_error)?)?;
    let lower = format!("{old}/");
    let upper = format!("{old}0");
    let base = volume_prefix(&volume);
    let (conflicts, tags, embeddings): (bool, bool, bool) = conn.query_row(
        "SELECT
            EXISTS(SELECT 1 FROM files WHERE volume_id=?1 AND missing=0 AND path=?2
                UNION ALL SELECT 1 FROM files WHERE volume_id=?1 AND missing=0 AND path>=?2||'/' AND path<?2||'0'),
            EXISTS(SELECT 1 FROM tag_relations WHERE target_key=?3 OR (target_key>=?3||'/' AND target_key<?3||'0')),
            EXISTS(SELECT 1 FROM files f JOIN image_embeddings e ON e.file_id=f.id
                WHERE f.volume_id=?1 AND f.missing=0 AND f.path>=?4 AND f.path<?5)",
        params![id, new, format!("{base}{old}"), lower, upper],
        |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
    )?;
    if conflicts {
        conn.execute(
            &format!(
                "{MOVED}
            UPDATE files SET missing=1 WHERE volume_id=?1 AND missing=0
            AND path IN (SELECT new_path FROM moved)"
            ),
            params![id, old, new, lower, upper],
        )?;
    }
    if tags {
        conn.execute(&format!("{MOVED}
            INSERT INTO tag_relations(tag_id,target_key,created_at)
            SELECT r.tag_id,?6||m.new_path,r.created_at
            FROM moved m JOIN tag_relations r ON r.target_key=?6||m.old_path
            JOIN tags t ON t.id=r.tag_id WHERE t.type=?7
            ON CONFLICT(tag_id,target_key) DO UPDATE SET created_at=min(tag_relations.created_at,excluded.created_at)"),
            params![id, old, new, lower, upper, base, DataType::File])?;
        conn.execute(
            &format!(
                "{MOVED}
            DELETE FROM tag_relations
            WHERE target_key IN (SELECT ?6||old_path FROM moved)
            AND EXISTS (SELECT 1 FROM tags WHERE id=tag_relations.tag_id AND type=?7)"
            ),
            params![id, old, new, lower, upper, base, DataType::File],
        )?;
    }
    if embeddings {
        conn.execute(
            &format!(
                "{MOVED}
            UPDATE image_embeddings AS e SET path=?6||m.new_path FROM moved m WHERE e.file_id=m.id"
            ),
            params![id, old, new, lower, upper, base],
        )?;
    }

    const SUBTREE: &str = "WHERE rowid IN (
        SELECT rowid FROM files WHERE volume_id=?1 AND path=?2 AND missing=0
        UNION ALL
        SELECT rowid FROM files WHERE volume_id=?1 AND path>=?4 AND path<?5 AND missing=0
    )";
    let mut kinds = Vec::new();
    if !matches!(change, PathChange::Trash) {
        let name = new.rsplit('/').next().unwrap();
        let clear = if matches!(change, PathChange::Restore) { "original_path=NULL,trashed_at=NULL," } else { "" };
        let mut update = conn.prepare(&format!(
            "UPDATE files SET {clear}
                file_name=CASE WHEN path=?2 THEN ?6 ELSE file_name END,
                path=?3||substr(path,length(?2)+1) {SUBTREE} RETURNING kind"
        ))?;
        let mut rows = update.query(params![id, old, new, lower, upper, name])?;
        while let Some(row) = rows.next()? {
            let kind = row.get(0)?;
            if !kinds.contains(&kind) {
                kinds.push(kind);
            }
        }
    } else {
        let now = plain_libs::utils::dbtime::now_iso_millis();
        conn.execute(
            &format!("UPDATE files SET original_path=path,trashed_at=?6,
                path=?3||substr(path,length(?2)+1) {SUBTREE}"),
            params![id, old, new, lower, upper, now],
        )?;
    }
    Ok(Some(kinds))
}
