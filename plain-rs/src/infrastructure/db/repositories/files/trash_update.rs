use super::{
    locate, path_ranges, path_text, relative_path, sql_error, volume_paths, volume_prefix,
};
use crate::features::enums::DataType;
use plain_libs::rusqlite::{Connection, OptionalExtension, Result, params, params_from_iter};
use std::path::Path;

const MOVED: &str = "WITH moved AS MATERIALIZED (
    SELECT id,path AS old_path,?3 AS new_path FROM files
    WHERE volume_id=?1 AND path=?2 AND missing=0
    UNION ALL
    SELECT id,path,?3||substr(path,length(?2)+1) FROM files
    WHERE volume_id=?1 AND path>=?4 AND path<?5 AND missing=0
)";

pub(super) fn trash_directory(conn: &Connection, source: &str, destination: &str) -> Result<bool> {
    let target = locate(destination)?;
    if !std::fs::symlink_metadata(&target.path)
        .map_err(sql_error)?
        .is_dir()
    {
        return Ok(false);
    }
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
        return Ok(false);
    };
    let Ok(source_relative) = Path::new(source).strip_prefix(root) else {
        return Ok(false);
    };
    if source_relative.as_os_str().is_empty() || target.path.starts_with(source) {
        return Ok(false);
    }
    #[cfg(target_os = "linux")]
    if plain_libs::platform::volumes::linux::mounts()
        .map_err(|error| sql_error(error.into_boxed_dyn_error()))?
        .iter()
        .any(|mount| mount.path.starts_with(source) || mount.path.starts_with(&target.path))
    {
        return Ok(false);
    }
    let absolute_prefix = format!("{source}/");
    for (other_id, other_root) in volume_paths(conn)? {
        if other_id == id {
            continue;
        }
        for (range, arguments) in path_ranges(
            &other_root,
            &volume_prefix(&other_root),
            source,
            &absolute_prefix,
            "path",
        ) {
            let live: bool = conn.query_row(
                &format!(
                    "SELECT EXISTS(SELECT 1 FROM files WHERE volume_id=? AND missing=0{range})"
                ),
                params_from_iter(std::iter::once(&other_id).chain(arguments.iter())),
                |row| row.get(0),
            )?;
            if live {
                return Ok(false);
            }
        }
    }

    let old = relative_path(source_relative)?;
    let new = relative_path(target.path.strip_prefix(root).map_err(sql_error)?)?;
    let lower = format!("{old}/");
    let upper = format!("{old}0");
    let base = volume_prefix(&volume);
    let now = plain_libs::utils::dbtime::now_iso_millis();

    conn.execute(
        &format!(
            "{MOVED}
        UPDATE files SET missing=1 WHERE volume_id=?1 AND missing=0
        AND path IN (SELECT new_path FROM moved)"
        ),
        params![id, old, new, lower, upper],
    )?;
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
        AND tag_id IN (SELECT id FROM tags WHERE type=?7)"
        ),
        params![id, old, new, lower, upper, base, DataType::File],
    )?;
    conn.execute(
        &format!(
            "{MOVED}
        UPDATE image_embeddings AS e SET path=?6||m.new_path FROM moved m WHERE e.file_id=m.id"
        ),
        params![id, old, new, lower, upper, base],
    )?;
    conn.execute(
        &format!(
            "{MOVED}
        UPDATE files AS f SET original_path=m.old_path,trashed_at=?6,path=m.new_path
        FROM moved m WHERE f.id=m.id"
        ),
        params![id, old, new, lower, upper, now],
    )?;
    Ok(true)
}
