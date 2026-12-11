use crate::features::enums::DataType;
use crate::features::prefs::Prefs;
use crate::features::prefs::settings::MediaSortBy;
use crate::features::services::files::provider_query::{self as query, Provider};
use crate::infrastructure::db::Db;
use crate::infrastructure::db::MediaFileRow;
use plain_libs::anyhow::Result;
use plain_libs::rusqlite::{params_from_iter, types::Value};

fn selection(db: &Db, prefs: &Prefs, data_type: DataType, text: &str) -> Result<(String, Vec<Value>)> {
    selection_with_trash(db, prefs, data_type, text, false)
}

fn selection_with_trash(
    db: &Db,
    prefs: &Prefs,
    data_type: DataType,
    text: &str,
    from_trash: bool,
) -> Result<(String, Vec<Value>)> {
    let provider = match data_type {
        DataType::Audio => Provider::Audio,
        DataType::Video => Provider::Video,
        DataType::Image => Provider::Image,
        DataType::Doc => Provider::Doc,
        _ => plain_libs::anyhow::bail!("Unsupported media catalog type"),
    };
    let fields = query::fields(db, text)?;
    let filters = fields
        .iter()
        .filter(|field| data_type != DataType::Doc || field.name != "text")
        .cloned()
        .collect::<Vec<_>>();
    let mut plan = query::plan(
        provider,
        &filters,
        &plain_libs::serde_json::Value::Null,
        None,
        text.is_empty(),
    )?;
    if data_type == DataType::Doc {
        for field in fields.iter().filter(|field| field.name == "text") {
            let (predicate, args) = crate::infrastructure::db::files::name_filter(&field.value);
            plan.clauses.push(predicate);
            plan.args.extend(args);
        }
    }
    plan.exclude_media_directories(prefs)?;
    Ok(selection_from_plan(data_type, plan, from_trash))
}

fn selection_from_plan(
    data_type: DataType,
    plan: query::Plan,
    from_trash: bool,
) -> (String, Vec<Value>) {
    let kind = match data_type {
        DataType::Audio => "kind='AUDIO'",
        DataType::Video => "kind='VIDEO'",
        DataType::Image => "kind='IMAGE'",
        DataType::Doc => "kind='DOC'",
        DataType::File => "kind IN ('FILE','DIRECTORY')",
        _ => "0",
    };
    let mut args = plan.args.into_iter().map(Value::Text).collect::<Vec<_>>();
    let mut clauses = vec![
        if from_trash || plan.trash.unwrap_or(false) {
            "trashed_at IS NOT NULL"
        } else {
            "trashed_at IS NULL"
        }
        .to_string(),
        "missing=0".into(),
        "indexed=1".into(),
        "is_available=1".into(),
    ];
    clauses.extend(plan.clauses);
    if plan.ids_column.is_some() {
        if plan.ids.is_empty() {
            clauses.push("0=1".into());
        } else {
            clauses.push(format!("_id IN ({})", vec!["?"; plan.ids.len()].join(",")));
            args.extend(plan.ids.into_iter().map(Value::Text));
        }
    }
    let sql = format!(
        "WITH selected AS (SELECT *,id AS _id,path AS _data,file_name AS _display_name,size_bytes AS _size FROM file_catalog WHERE {kind})"
    );
    (
        format!(
            "{sql} SELECT {{columns}} FROM selected WHERE {}",
            clauses.join(" AND ")
        ),
        args,
    )
}

pub fn rows(
    db: &Db,
    prefs: &Prefs,
    data_type: DataType,
    query: &str,
    sort: MediaSortBy,
    limit: u32,
    offset: u32,
) -> Result<Vec<MediaFileRow>> {
    selected_rows(
        db,
        data_type,
        selection(db, prefs, data_type, query)?,
        sort,
        limit,
        offset,
    )
}

pub fn rows_with_plan(
    db: &Db,
    prefs: &Prefs,
    data_type: DataType,
    mut plan: query::Plan,
    sort: MediaSortBy,
    limit: u32,
    offset: u32,
) -> Result<Vec<MediaFileRow>> {
    plan.exclude_media_directories(prefs)?;
    selected_rows(
        db,
        data_type,
        selection_from_plan(data_type, plan, false),
        sort,
        limit,
        offset,
    )
}

fn selected_rows(
    db: &Db,
    data_type: DataType,
    (sql, mut args): (String, Vec<Value>),
    sort: MediaSortBy,
    limit: u32,
    offset: u32,
) -> Result<Vec<MediaFileRow>> {
    let order = crate::infrastructure::db::files::media_order_sql(sort);
    args.extend([
        Value::Integer(i64::from(limit)),
        Value::Integer(i64::from(offset)),
    ]);
    let sql = format!(
        "{} ORDER BY {order} LIMIT ? OFFSET ?",
        sql.replace("{columns}", crate::infrastructure::db::media_file::COLUMNS)
    );
    Ok(db.with_media_reader(|conn| {
        let mut statement = conn.prepare(&sql)?;
        statement
            .query_map(
                params_from_iter(args.iter()),
                crate::infrastructure::db::media_file::from_row,
            )?
            .collect::<plain_libs::rusqlite::Result<Vec<_>>>()
    })?)
}

pub fn count(db: &Db, prefs: &Prefs, data_type: DataType, query: &str) -> Result<i64> {
    let (sql, args) = selection(db, prefs, data_type, query)?;
    Ok(db.with_media_reader(|conn| {
        conn.query_row(
            &sql.replace("{columns}", "COUNT(*)"),
            params_from_iter(args.iter()),
            |row| row.get(0),
        )
    })?)
}

pub fn ids(db: &Db, prefs: &Prefs, data_type: DataType, query: &str, from_trash: bool) -> Result<Vec<String>> {
    let (sql, args) = selection_with_trash(db, prefs, data_type, query, from_trash)?;
    let sql = format!(
        "{} ORDER BY updated_at DESC,file_id",
        sql.replace("{columns}", "id")
    );
    Ok(db.with_conn(|conn| {
        let mut statement = conn.prepare(&sql)?;
        statement
            .query_map(params_from_iter(args.iter()), |row| row.get(0))?
            .collect::<plain_libs::rusqlite::Result<Vec<_>>>()
    })?)
}

pub fn document_extensions(db: &Db, prefs: &Prefs, query: &str) -> Result<Vec<(String, i32)>> {
    let (sql, args) = selection(db, prefs, DataType::Doc, query)?;
    Ok(db.with_conn(|conn| -> plain_libs::rusqlite::Result<_> {
        let mut statement = conn.prepare(&sql.replace("{columns}", "file_name"))?;
        let mut counts = std::collections::BTreeMap::new();
        let paths =
            statement.query_map(params_from_iter(args.iter()), |row| row.get::<_, String>(0))?;
        for path in paths {
            add_document_extension(&mut counts, &path?);
        }
        Ok(counts.into_iter().collect())
    })?)
}

pub fn add_document_extension(counts: &mut std::collections::BTreeMap<String, i32>, path: &str) {
    if let Some(extension) = std::path::Path::new(path)
        .extension()
        .filter(|value| !value.is_empty())
    {
        *counts
            .entry(extension.to_string_lossy().to_uppercase())
            .or_default() += 1;
    }
}

pub fn buckets(db: &Db, prefs: &Prefs, data_type: DataType) -> Result<Vec<super::media_buckets::Bucket>> {
    use super::media_buckets::{Buckets, CoverItem};

    let (sql, args) = selection(db, prefs, data_type, "")?;
    let order = crate::infrastructure::db::files::media_order_sql(MediaSortBy::UpdatedAtDesc);
    let sql = format!(
        "{} ORDER BY {order}",
        sql.replace("{columns}", "bucket_id,size_bytes,path,updated_at,thumb_hash"),
    );
    let mut buckets = Buckets::new(plain_libs::utils::sort_name::sort_name);
    db.with_conn(|conn| -> Result<()> {
        let mut statement = conn.prepare(&sql)?;
        let mut rows = statement.query(params_from_iter(args.iter()))?;
        while let Some(row) = rows.next()? {
            let id = row.get_ref(0)?.as_str()?;
            let name = std::path::Path::new(id)
                .file_name()
                .and_then(|name| name.to_str())
                .unwrap_or(id);
            buckets.add(id, name, row.get(1)?, || {
                Ok(CoverItem {
                    path: row.get(2)?,
                    updated_at: row.get(3)?,
                    thumb_hash: row.get(4)?,
                })
            })?;
        }
        Ok(())
    })?;
    Ok(buckets.finish())
}

#[cfg(test)]
#[path = "../../../../../tests/plain-rs/unit/features/services/files/media_catalog.rs"]
mod tests;
