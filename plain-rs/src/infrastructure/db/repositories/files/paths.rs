use super::sql_error;
use plain_libs::utils::file_path::index_text;
use plain_libs::rusqlite::{Connection, Params, Result, params_from_iter};
use std::collections::HashSet;

pub(crate) struct CatalogPath {
    pub id: String,
    pub path: String,
    pub data_type: i32,
    pub missing: bool,
    pub available: bool,
    pub trashed: bool,
    pub indexed: bool,
}

fn read_paths(
    connection: &Connection,
    source: &str,
    args: impl Params,
) -> Result<Vec<CatalogPath>> {
    connection
        .prepare_cached(&format!(
            "SELECT c.id,c.path,c.data_type,c.missing,c.is_available,c.trashed,c.indexed FROM {source}"
        ))?
        .query_map(args, |row| {
            Ok(CatalogPath {
                id: row.get(0)?,
                path: row.get(1)?,
                data_type: row.get(2)?,
                missing: row.get(3)?,
                available: row.get(4)?,
                trashed: row.get(5)?,
                indexed: row.get(6)?,
            })
        })?
        .collect()
}

pub(crate) fn volume_paths(connection: &Connection) -> Result<Vec<(String, String)>> {
    connection
        .prepare_cached("SELECT id,path FROM volumes")?
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?
        .collect()
}

pub(crate) fn volume_prefix(volume: &str) -> String {
    if volume.ends_with('/') {
        volume.to_owned()
    } else {
        format!("{volume}/")
    }
}

fn exact_relative_path<'a>(
    volume: &str,
    volume_prefix: &str,
    absolute: &'a str,
) -> Option<&'a str> {
    if absolute == volume {
        Some("")
    } else {
        absolute
            .strip_prefix(volume_prefix)
            .filter(|relative| !relative.is_empty())
    }
}

pub(crate) fn path_ranges(
    volume: &str,
    path: &str,
    column: &str,
) -> Vec<(String, Vec<String>)> {
    let volume = index_text(volume);
    let path = index_text(path);
    let volume_prefix = volume_prefix(&volume);
    let prefix = format!("{}/", path.trim_end_matches('/'));
    if volume.starts_with(&prefix) {
        return vec![(String::new(), Vec::new())];
    }
    let mut ranges = Vec::new();
    if let Some(relative) = exact_relative_path(&volume, &volume_prefix, &path) {
        ranges.push((format!(" AND {column}=?"), vec![relative.to_owned()]));
    }
    if let Some(relative) = prefix.strip_prefix(&volume_prefix) {
        if relative.is_empty() {
            ranges.push((format!(" AND {column}>''"), Vec::new()));
        } else {
            let (head, separator) = relative.split_at(relative.len() - 1);
            let upper = format!("{head}{}", char::from(separator.as_bytes()[0] + 1));
            ranges.push((
                format!(" AND {column}>=? AND {column}<?"),
                vec![relative.to_owned(), upper],
            ));
        }
    }
    ranges
}

pub(crate) fn catalog_at_paths(
    connection: &Connection,
    paths: &[String],
) -> Result<Vec<CatalogPath>> {
    if paths.is_empty() {
        return Ok(Vec::new());
    }
    let volumes = volume_paths(connection)?;
    let paths = paths.iter().map(|path| index_text(path)).collect::<Vec<_>>();
    let mut keys = HashSet::new();
    for (id, volume) in &volumes {
        let prefix = volume_prefix(volume);
        for path in &paths {
            if let Some(relative) = exact_relative_path(volume, &prefix, path) {
                keys.insert((id.as_str(), relative));
            }
        }
    }
    if keys.is_empty() {
        return Ok(Vec::new());
    }
    let keys = plain_libs::serde_json::to_string(&keys).map_err(sql_error)?;
    read_paths(
        connection,
        "json_each(?1) AS requested CROSS JOIN file_catalog AS c
         ON c.volume_id=requested.value->>0 AND c.relative_path=requested.value->>1",
        [keys],
    )
}

pub(crate) fn catalog_under_path(
    connection: &Connection,
    path: &str,
) -> Result<Vec<CatalogPath>> {
    let mut matches = Vec::new();
    for (id, volume) in volume_paths(connection)? {
        for (predicate, args) in path_ranges(
            &volume,
            path,
            "c.relative_path",
        ) {
            matches.extend(read_paths(
                connection,
                &format!("file_catalog AS c WHERE c.volume_id=?{predicate}"),
                params_from_iter(std::iter::once(&id).chain(args.iter())),
            )?);
        }
    }
    Ok(matches)
}
