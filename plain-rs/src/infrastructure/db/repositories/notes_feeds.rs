use crate::features::enums::DataType;
use plain_libs::rusqlite::{OptionalExtension, params, params_from_iter, types::Value};

use crate::infrastructure::db::Db;
pub use crate::infrastructure::db::models::notes_feeds::FeedEntryRow;
pub use crate::infrastructure::db::models::notes_feeds::{FeedError, FeedErrorCode};
pub use crate::infrastructure::db::models::notes_feeds::FeedRow;
pub use crate::infrastructure::db::models::notes_feeds::NoteRow;

const NOTE_COLUMNS: &str = "id,title,content,deleted_at,created_at,updated_at";
const FEED_COLUMNS: &str =
    "id,name,url,logo,fetch_full_content,last_sync_at,last_error,created_at,updated_at";
const ENTRY_COLUMNS: &str = "id,title,url,image,description,author,content,feed_id,source_entry_id,published_at,is_read,created_at,updated_at";

fn note_from_row(row: &plain_libs::rusqlite::Row<'_>) -> plain_libs::rusqlite::Result<NoteRow> {
    Ok(NoteRow {
        id: row.get(0)?,
        title: row.get(1)?,
        content: row.get(2)?,
        deleted_at: row.get(3)?,
        created_at: row.get(4)?,
        updated_at: row.get(5)?,
    })
}

fn feed_from_row(row: &plain_libs::rusqlite::Row<'_>) -> plain_libs::rusqlite::Result<FeedRow> {
    Ok(FeedRow {
        id: row.get(0)?,
        name: row.get(1)?,
        url: row.get(2)?,
        logo: row.get(3)?,
        fetch_full_content: row.get::<_, i64>(4)? != 0,
        last_sync_at: row.get(5)?,
        last_error: plain_libs::serde_json::from_str(&row.get::<_, String>(6)?).map_err(|error| {
            plain_libs::rusqlite::Error::FromSqlConversionFailure(
                6,
                plain_libs::rusqlite::types::Type::Text,
                Box::new(error),
            )
        })?,
        created_at: row.get(7)?,
        updated_at: row.get(8)?,
    })
}

fn entry_from_row(row: &plain_libs::rusqlite::Row<'_>) -> plain_libs::rusqlite::Result<FeedEntryRow> {
    Ok(FeedEntryRow {
        id: row.get(0)?,
        title: row.get(1)?,
        url: row.get(2)?,
        image: row.get(3)?,
        description: row.get(4)?,
        author: row.get(5)?,
        content: row.get(6)?,
        feed_id: row.get(7)?,
        source_entry_id: row.get(8)?,
        published_at: row.get(9)?,
        is_read: row.get::<_, i64>(10)? != 0,
        created_at: row.get(11)?,
        updated_at: row.get(12)?,
    })
}

/// Compile a query DSL string into SQL for the notes / feed-entry tables.
///
/// A field this table does not understand is an error, never a silent drop:
/// dropping it used to leave the clause list empty, which rendered as `1=1`
/// and turned any bulk mutation naming a misspelt field into a whole-table
/// operation indistinguishable from the `all:true` sentinel. The same rule
/// rejects a field that parses but contributes nothing, so no query can reach
/// `1=1` without saying `all:true`.
///
/// A blank query is not an error — "no filter" is what `query: ""` means on the
/// read paths. The blank guard for bulk mutations lives in `explicit()`.
fn query_filter(
    query: &str,
    notes: bool,
    force_trashed: Option<bool>,
) -> Result<(String, Vec<Value>), String> {
    let kind = if notes { "note" } else { "feed entry" };
    let fields = plain_libs::utils::search_dsl::parse(query);
    let mut clauses = Vec::new();
    let mut values = Vec::new();
    // Counts clauses the caller's own fields produced. The implicit deleted_at
    // scope clause below is not one of them — it is present for every notes
    // query, so it cannot tell "unfiltered" apart from "nothing I asked for
    // was understood".
    let mut from_fields = 0usize;
    let mut whole_table = false;
    if notes {
        let trashed = force_trashed.unwrap_or_else(|| {
            fields
                .iter()
                .any(|f| f.name == "trash" && f.value == "true")
        });
        clauses.push(
            if trashed {
                "deleted_at IS NOT NULL"
            } else {
                "deleted_at IS NULL"
            }
            .to_string(),
        );
    }
    for field in fields {
        match field.name.as_str() {
            "text" => {
                if field.value.is_empty() {
                    // No term to search for. Widening to every row here is the
                    // exact hazard the from_fields check exists to stop.
                    continue;
                }
                clauses.push(
                    if notes {
                        "content LIKE ? ESCAPE '\\'"
                    } else {
                        "(title LIKE ? ESCAPE '\\' OR description LIKE ? ESCAPE '\\' OR content LIKE ? ESCAPE '\\')"
                    }
                    .to_string(),
                );
                let pattern = format!(
                    "%{}%",
                    field
                        .value
                        .replace('\\', "\\\\")
                        .replace('%', "\\%")
                        .replace('_', "\\_")
                );
                for _ in 0..if notes { 1 } else { 3 } {
                    values.push(Value::Text(pattern.clone()));
                }
            }
            "ids" => {
                let ids: Vec<_> = field.value.split(',').filter(|s| !s.is_empty()).collect();
                if ids.is_empty() {
                    clauses.push("0=1".to_string());
                } else {
                    clauses.push(format!("id IN ({})", vec!["?"; ids.len()].join(",")));
                    values.extend(ids.into_iter().map(|id| Value::Text(id.to_string())));
                }
            }
            "tag_id" => {
                clauses.push(
                    "id IN (SELECT target_key FROM tag_relations WHERE tag_id=?)".to_string(),
                );
                values.push(Value::Text(field.value));
            }
            "read" if !notes => {
                clauses.push("is_read=?".into());
                values.push(Value::Integer(i64::from(field.value == "true")));
            }
            "feed_id" if !notes => {
                clauses.push("feed_id=?".to_string());
                values.push(Value::Text(field.value));
            }
            "today" if !notes && field.value == "true" => {
                clauses.push("published_at>=?".to_string());
                values.push(Value::Text(
                    plain_libs::local_time::Local::now()
                        .date_naive()
                        .and_hms_opt(0, 0, 0)
                        .unwrap()
                        .and_local_timezone(plain_libs::local_time::Local)
                        .earliest()
                        .unwrap()
                        .with_timezone(&plain_libs::chrono::Utc)
                        .to_rfc3339_opts(plain_libs::chrono::SecondsFormat::Millis, true),
                ));
            }
            "created_at"
                if !notes && ["=", "!=", ">", ">=", "<", "<="].contains(&field.op.as_str()) =>
            {
                clauses.push(format!("created_at {} ?", field.op));
                values.push(Value::Text(field.value));
            }
            // The one query that is allowed to select every row without
            // naming a field. `continue` so it is not counted as a filter.
            "all" if field.value == "true" => {
                whole_table = true;
                continue;
            }
            // Already consumed above to pick the deleted_at scope, so it adds
            // no clause of its own — but it did shape the query.
            "trash" if notes => {}
            _ => return Err(format!("unsupported {kind} filter: {}", field.name)),
        }
        from_fields += 1;
    }
    if !query.trim().is_empty() && from_fields == 0 && !whole_table {
        return Err(format!(
            "query {query:?} selects no {kind} rows — none of its fields filter this table; \
             pass 'all:true' to target every row on purpose"
        ));
    }
    Ok((
        if clauses.is_empty() {
            "1=1".to_string()
        } else {
            clauses.join(" AND ")
        },
        values,
    ))
}

/// Same as [query_filter], carrying a rejected query as a rusqlite error so the
/// `impl Db` methods below stay `plain_libs::rusqlite::Result`.
///
/// `ModuleError` would describe this better ("our layer refused, SQLite said
/// nothing") but it only exists under rusqlite's `vtab` feature, which this
/// crate does not enable. `InvalidParameterName` is the variant already used to
/// carry a message out of this layer, and the offending field really is an
/// invalid parameter.
fn filter(
    query: &str,
    notes: bool,
    force_trashed: Option<bool>,
) -> plain_libs::rusqlite::Result<(String, Vec<Value>)> {
    query_filter(query, notes, force_trashed).map_err(plain_libs::rusqlite::Error::InvalidParameterName)
}

impl Db {
    pub fn notes_list(
        &self,
        query: &str,
        limit: i64,
        offset: i64,
    ) -> plain_libs::rusqlite::Result<Vec<NoteRow>> {
        let (where_sql, mut values) = filter(query, true, None)?;
        values.push(Value::Integer(limit.max(0)));
        values.push(Value::Integer(offset.max(0)));
        self.with_conn(|c| {
            let mut stmt = c.prepare(&format!("SELECT {NOTE_COLUMNS} FROM notes WHERE {where_sql} ORDER BY updated_at DESC, id DESC LIMIT ? OFFSET ?"))?;
            stmt.query_map(params_from_iter(values), note_from_row)?.collect()
        })
    }

    pub fn notes_count(&self, query: &str) -> plain_libs::rusqlite::Result<i32> {
        let (where_sql, values) = filter(query, true, None)?;
        self.with_conn(|c| {
            c.query_row(
                &format!("SELECT COUNT(*) FROM notes WHERE {where_sql}"),
                params_from_iter(values),
                |r| r.get(0),
            )
        })
    }

    pub fn note_ids(
        &self,
        query: &str,
        force_trashed: Option<bool>,
    ) -> plain_libs::rusqlite::Result<Vec<String>> {
        let (where_sql, values) = filter(query, true, force_trashed)?;
        self.with_conn(|c| {
            let mut stmt = c.prepare(&format!("SELECT id FROM notes WHERE {where_sql}"))?;
            stmt.query_map(params_from_iter(values), |r| r.get(0))?
                .collect()
        })
    }

    pub fn note_get(&self, id: &str) -> plain_libs::rusqlite::Result<Option<NoteRow>> {
        self.with_conn(|c| {
            c.query_row(
                &format!("SELECT {NOTE_COLUMNS} FROM notes WHERE id=?"),
                [id],
                note_from_row,
            )
            .optional()
        })
    }

    pub fn note_save(
        &self,
        id: &str,
        title: &str,
        content: &str,
        now: &str,
    ) -> plain_libs::rusqlite::Result<NoteRow> {
        self.with_conn(|c| {
            c.execute("INSERT INTO notes(id,title,content,created_at,updated_at) VALUES(?1,?2,?3,?4,?4) ON CONFLICT(id) DO UPDATE SET title=excluded.title,content=excluded.content,updated_at=excluded.updated_at", params![id,title,content,now])?;
            c.query_row(&format!("SELECT {NOTE_COLUMNS} FROM notes WHERE id=?"), [id], note_from_row)
        })
    }

    pub fn notes_set_deleted(&self, query: &str, deleted: bool, now: &str) -> plain_libs::rusqlite::Result<usize> {
        let (condition, mut values) = filter(query, true, Some(!deleted))?;
        values.insert(0, Value::Text(now.into()));
        let time = if deleted { "?1" } else { "NULL" };
        let sql = format!("UPDATE notes SET deleted_at={time},updated_at=?1 WHERE {condition}");
        if deleted {
            self.change_tagged(sql, values, DataType::Note)
        } else {
            self.with_conn(|c| c.execute(&sql, params_from_iter(values)))
        }
    }

    pub fn notes_delete(&self, query: &str) -> plain_libs::rusqlite::Result<usize> {
        let (condition, values) = filter(query, true, Some(true))?;
        self.change_tagged(format!("DELETE FROM notes WHERE {condition}"), values, DataType::Note)
    }

    fn change_tagged(&self, sql: String, values: Vec<Value>, kind: DataType) -> plain_libs::rusqlite::Result<usize> {
        self.with_conn(|c| {
            let tx = c.unchecked_transaction()?;
            let ids = tx.prepare(&format!("{sql} RETURNING id"))?
                .query_map(params_from_iter(values), |r| r.get::<_,String>(0))?
                .collect::<plain_libs::rusqlite::Result<Vec<_>>>()?;
            tx.execute("DELETE FROM tag_relations WHERE target_key IN (SELECT value FROM json_each(?1)) AND EXISTS (SELECT 1 FROM tags WHERE id=tag_relations.tag_id AND type=?2)",
                params![crate::infrastructure::db::json_param(&ids)?,kind])?;
            tx.commit()?;
            Ok(ids.len())
        })
    }

    pub fn save_feed_notes(&self, query: &str, now: &str) -> plain_libs::rusqlite::Result<Vec<String>> {
        let (condition, mut values) = filter(query, false, None)?;
        values.insert(0,Value::Text(now.into()));
        self.with_conn(|c| c.prepare(&format!("INSERT INTO notes(id,title,content,created_at,updated_at)
            SELECT id,title,'# '||title||char(10,10)||CASE WHEN content='' THEN description ELSE content END,?1,?1
            FROM feed_entries WHERE {condition} ORDER BY published_at DESC,id DESC
            ON CONFLICT(id) DO UPDATE SET title=excluded.title,content=excluded.content,updated_at=excluded.updated_at RETURNING id"))?
            .query_map(params_from_iter(values),|r|r.get(0))?.collect())
    }

    pub fn feeds_list(&self) -> plain_libs::rusqlite::Result<Vec<FeedRow>> {
        self.with_conn(|c| {
            let mut stmt = c.prepare(&format!(
                "SELECT {FEED_COLUMNS} FROM feeds ORDER BY name COLLATE NOCASE"
            ))?;
            stmt.query_map([], feed_from_row)?.collect()
        })
    }

    pub(crate) fn feeds_at_ids(&self, ids: &[String]) -> plain_libs::rusqlite::Result<Vec<FeedRow>> {
        self.with_conn(|c| c.prepare("SELECT f.id,f.name,f.url,f.logo,f.fetch_full_content,f.last_sync_at,f.last_error,f.created_at,f.updated_at
            FROM json_each(?) j CROSS JOIN feeds f ON f.id=j.value ORDER BY j.key")?
            .query_map([crate::infrastructure::db::json_param(ids)?],feed_from_row)?.collect())
    }

    pub fn feed_get(&self, id: &str) -> plain_libs::rusqlite::Result<Option<FeedRow>> {
        self.with_conn(|c| {
            c.query_row(
                &format!("SELECT {FEED_COLUMNS} FROM feeds WHERE id=?"),
                [id],
                feed_from_row,
            )
            .optional()
        })
    }

    pub fn feed_get_by_url(&self, url: &str) -> plain_libs::rusqlite::Result<Option<FeedRow>> {
        self.with_conn(|c| {
            c.query_row(
                &format!("SELECT {FEED_COLUMNS} FROM feeds WHERE url=?"),
                [url],
                feed_from_row,
            )
            .optional()
        })
    }

    pub fn feed_save(
        &self,
        id: &str,
        name: &str,
        url: &str,
        fetch_full_content: bool,
        now: &str,
    ) -> plain_libs::rusqlite::Result<FeedRow> {
        self.with_conn(|c| {
            c.execute("INSERT INTO feeds(id,name,url,logo,fetch_full_content,created_at,updated_at) VALUES(?1,?2,?3,'',?4,?5,?5) ON CONFLICT(id) DO UPDATE SET name=excluded.name,url=excluded.url,fetch_full_content=excluded.fetch_full_content,updated_at=excluded.updated_at", params![id,name,url,fetch_full_content,now])?;
            c.query_row(&format!("SELECT {FEED_COLUMNS} FROM feeds WHERE id=?"), [id], feed_from_row)
        })
    }

    pub fn feed_update(
        &self,
        id: &str,
        name: Option<&str>,
        url: Option<&str>,
        fetch_full_content: Option<bool>,
        now: &str,
    ) -> plain_libs::rusqlite::Result<Option<FeedRow>> {
        self.with_conn(|connection| {
            let affected = connection.execute(
                "UPDATE feeds SET name=COALESCE(?2,name),url=COALESCE(?3,url),fetch_full_content=COALESCE(?4,fetch_full_content),updated_at=?5 WHERE id=?1",
                params![id, name, url, fetch_full_content, now],
            )?;
            if affected == 0 {
                return Ok(None);
            }
            connection.query_row(&format!("SELECT {FEED_COLUMNS} FROM feeds WHERE id=?1"), [id], feed_from_row).map(Some)
        })
    }

    pub fn feed_delete(&self, id: &str) -> plain_libs::rusqlite::Result<bool> {
        self.with_conn(|c| {
            let tx = c.unchecked_transaction()?;
            tx.execute("DELETE FROM tag_relations WHERE target_key IN (SELECT id FROM feed_entries WHERE feed_id=?1) AND EXISTS (SELECT 1 FROM tags WHERE id=tag_relations.tag_id AND type=?2)", params![id, DataType::FeedEntry])?;
            tx.execute("DELETE FROM feed_entries WHERE feed_id=?", [id])?;
            let count = tx.execute("DELETE FROM feeds WHERE id=?", [id])?;
            tx.commit()?;
            Ok(count > 0)
        })
    }

    pub fn feed_entry_get(&self, id: &str) -> plain_libs::rusqlite::Result<Option<FeedEntryRow>> {
        self.with_conn(|c| {
            c.query_row(
                &format!("SELECT {ENTRY_COLUMNS} FROM feed_entries WHERE id=?"),
                [id],
                entry_from_row,
            )
            .optional()
        })
    }

    pub fn feed_entries_list(
        &self,
        query: &str,
        limit: i64,
        offset: i64,
    ) -> plain_libs::rusqlite::Result<Vec<FeedEntryRow>> {
        let (where_sql, mut values) = filter(query, false, None)?;
        values.push(Value::Integer(limit.max(0)));
        values.push(Value::Integer(offset.max(0)));
        self.with_conn(|c| {
            let mut stmt = c.prepare(&format!("SELECT {ENTRY_COLUMNS} FROM feed_entries WHERE {where_sql} ORDER BY published_at DESC, id DESC LIMIT ? OFFSET ?"))?;
            stmt.query_map(params_from_iter(values), entry_from_row)?.collect()
        })
    }

    pub fn feed_entry_ids(&self, query: &str) -> plain_libs::rusqlite::Result<Vec<String>> {
        let (where_sql, values) = filter(query, false, None)?;
        self.with_conn(|connection| {
            let mut statement =
                connection.prepare(&format!("SELECT id FROM feed_entries WHERE {where_sql}"))?;
            statement
                .query_map(params_from_iter(values), |row| row.get(0))?
                .collect()
        })
    }

    pub fn feed_entry_count(&self, query: &str) -> plain_libs::rusqlite::Result<i32> {
        let (where_sql, values) = filter(query, false, None)?;
        self.with_conn(|c| {
            c.query_row(
                &format!("SELECT COUNT(*) FROM feed_entries WHERE {where_sql}"),
                params_from_iter(values),
                |r| r.get(0),
            )
        })
    }

    pub fn feed_entry_counts(&self) -> plain_libs::rusqlite::Result<Vec<(String, i32)>> {
        self.with_conn(|c| {
            let mut stmt = c.prepare("SELECT feeds.id, COUNT(feed_entries.id) FROM feeds LEFT JOIN feed_entries ON feed_entries.feed_id=feeds.id GROUP BY feeds.id ORDER BY feeds.name COLLATE NOCASE")?;
            stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect()
        })
    }

    pub fn feed_entries_insert(
        &self,
        entries: &[FeedEntryRow],
    ) -> plain_libs::rusqlite::Result<Vec<FeedEntryRow>> {
        self.with_conn(|c| {
            let tx = c.unchecked_transaction()?;
            let mut inserted = Vec::new();
            let mut stmt = tx.prepare(&format!("INSERT INTO feed_entries({ENTRY_COLUMNS})
                SELECT value->>'id',value->>'title',value->>'url',value->>'image',value->>'description',value->>'author',value->>'content',
                    value->>'feed_id',value->>'source_entry_id',value->>'published_at',value->>'is_read',value->>'created_at',value->>'updated_at'
                FROM json_each(?) WHERE true ON CONFLICT(feed_id,source_entry_id) DO NOTHING RETURNING {ENTRY_COLUMNS}"))?;
            for batch in entries.chunks(256) {
                let mut rows = batch.to_vec();
                for row in &mut rows {
                    for time in [&mut row.published_at,&mut row.created_at,&mut row.updated_at] {
                        *time = plain_libs::utils::dbtime::normalize(time)?;
                    }
                }
                for row in stmt.query_map([crate::infrastructure::db::json_param(&rows)?], entry_from_row)? {
                    inserted.push(row?);
                }
            }
            drop(stmt);
            tx.commit()?;
            Ok(inserted)
        })
    }

    pub fn feed_entry_set_content(
        &self,
        id: &str,
        content: &str,
        now: &str,
    ) -> plain_libs::rusqlite::Result<()> {
        self.with_conn(|c| {
            c.execute(
                "UPDATE feed_entries SET content=?,updated_at=? WHERE id=?",
                params![content, now, id],
            )
            .map(|_| ())
        })
    }

    pub fn feed_entries_delete(&self, query: &str) -> plain_libs::rusqlite::Result<usize> {
        let (where_sql, values) = filter(query, false, None)?;
        self.change_tagged(format!("DELETE FROM feed_entries WHERE {where_sql}"), values, DataType::FeedEntry)
    }
}
