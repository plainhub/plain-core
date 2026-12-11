//! Cross-platform bookmark storage in the shared SQLite database.
//! The tables are created when [`Db::open`] opens the database.

use plain_libs::rusqlite::{OptionalExtension, params};

use crate::infrastructure::db::Db;
pub use crate::infrastructure::db::models::bookmark::DBookmark;
pub use crate::infrastructure::db::models::bookmark::DBookmarkGroup;
use crate::infrastructure::db::now_iso;

fn row_to_bookmark(row: &plain_libs::rusqlite::Row<'_>) -> plain_libs::rusqlite::Result<DBookmark> {
    Ok(DBookmark {
        id: row.get(0)?,
        url: row.get(1)?,
        title: row.get(2)?,
        favicon_path: row.get(3)?,
        group_id: row.get(4)?,
        pinned: row.get::<_, i32>(5)? != 0,
        click_count: row.get(6)?,
        last_clicked_at: row.get(7)?,
        sort_order: row.get(8)?,
        created_at: row.get(9)?,
        updated_at: row.get(10)?,
    })
}

fn row_to_bookmark_group(row: &plain_libs::rusqlite::Row<'_>) -> plain_libs::rusqlite::Result<DBookmarkGroup> {
    Ok(DBookmarkGroup {
        id: row.get(0)?,
        name: row.get(1)?,
        collapsed: row.get::<_, i32>(2)? != 0,
        sort_order: row.get(3)?,
        created_at: row.get(4)?,
        updated_at: row.get(5)?,
    })
}

const BOOKMARK_COLUMNS: &str = "id,url,title,favicon_path,group_id,pinned,click_count,last_clicked_at,sort_order,created_at,updated_at";

pub fn get_bookmarks(db: &Db) -> Vec<DBookmark> {
    db.with_conn(|conn| {
        let mut stmt = match conn.prepare(&format!(
            "SELECT {BOOKMARK_COLUMNS} FROM bookmarks ORDER BY pinned DESC, sort_order ASC, id ASC"
        )) {
            Ok(s) => s,
            Err(_) => return vec![],
        };
        stmt.query_map(params![], row_to_bookmark)
            .ok()
            .map(|iter| iter.filter_map(|r| r.ok()).collect())
            .unwrap_or_default()
    })
}

pub fn get_bookmark_by_id(db: &Db, id: &str) -> plain_libs::rusqlite::Result<Option<DBookmark>> {
    db.with_conn(|conn| {
        conn.query_row(
            &format!("SELECT {BOOKMARK_COLUMNS} FROM bookmarks WHERE id=?"),
            params![id],
            row_to_bookmark,
        )
        .optional()
    })
}

pub fn get_bookmarks_by_group_id(db: &Db, group_id: &str) -> Vec<DBookmark> {
    db.with_conn(|conn| {
        let mut stmt = match conn.prepare(&format!(
            "SELECT {BOOKMARK_COLUMNS} FROM bookmarks WHERE group_id IS ? ORDER BY pinned DESC, sort_order ASC, id ASC"
        )) {
            Ok(s) => s,
            Err(_) => return vec![],
        };
        stmt.query_map(params![(!group_id.is_empty()).then_some(group_id)], row_to_bookmark)
            .ok()
            .map(|iter| iter.filter_map(|r| r.ok()).collect())
            .unwrap_or_default()
    })
}

pub fn insert_bookmark(db: &Db, bookmark: &DBookmark) -> plain_libs::rusqlite::Result<usize> {
    db.with_conn(|conn| insert_bookmark_with_conn(conn, bookmark))
}

pub(crate) fn insert_bookmark_with_conn(
    conn: &plain_libs::rusqlite::Connection,
    bookmark: &DBookmark,
) -> plain_libs::rusqlite::Result<usize> {
    conn.execute(
            "INSERT INTO bookmarks (id,url,title,favicon_path,group_id,pinned,click_count,last_clicked_at,sort_order,created_at,updated_at) \
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11)",
            params![
                bookmark.id,
                bookmark.url,
                bookmark.title,
                bookmark.favicon_path,
                bookmark.group_id,
                bookmark.pinned as i32,
                bookmark.click_count,
                bookmark.last_clicked_at.as_deref().map(plain_libs::utils::dbtime::normalize).transpose()?,
                bookmark.sort_order,
                plain_libs::utils::dbtime::normalize(&bookmark.created_at)?,
                plain_libs::utils::dbtime::normalize(&bookmark.updated_at)?
            ],
        )
}

pub fn update_bookmark(db: &Db, bookmark: &DBookmark) -> plain_libs::rusqlite::Result<usize> {
    db.with_conn(|conn| {
        conn.execute(
            "UPDATE bookmarks SET url=?1,title=?2,favicon_path=?3,group_id=?4,pinned=?5,click_count=?6,last_clicked_at=?7,sort_order=?8,updated_at=?9 WHERE id=?10",
            params![
                bookmark.url,
                bookmark.title,
                bookmark.favicon_path,
                bookmark.group_id,
                bookmark.pinned as i32,
                bookmark.click_count,
                bookmark.last_clicked_at.as_deref().map(plain_libs::utils::dbtime::normalize).transpose()?,
                bookmark.sort_order,
                plain_libs::utils::dbtime::normalize(&bookmark.updated_at)?,
                bookmark.id
            ],
        )
    })
}

pub fn delete_bookmarks(db: &Db, ids: &[String]) -> plain_libs::rusqlite::Result<i32> {
    delete_bookmarks_with_rows(db, ids).map(|rows| rows.len() as i32)
}

pub fn delete_bookmarks_with_rows(db: &Db, ids: &[String]) -> plain_libs::rusqlite::Result<Vec<DBookmark>> {
    if ids.is_empty() {
        return Ok(vec![]);
    }
    db.with_conn(|conn| {
        let tx = conn.unchecked_transaction()?;
        let placeholders = (1..=ids.len())
            .map(|i| format!("?{i}"))
            .collect::<Vec<_>>()
            .join(", ");
        let rows = {
            let mut stmt = tx.prepare(&format!(
                "SELECT {BOOKMARK_COLUMNS} FROM bookmarks WHERE id IN ({placeholders})"
            ))?;
            stmt.query_map(plain_libs::rusqlite::params_from_iter(ids.iter()), row_to_bookmark)?
                .collect::<plain_libs::rusqlite::Result<Vec<_>>>()?
        };
        tx.execute(
            &format!("DELETE FROM bookmarks WHERE id IN ({placeholders})"),
            plain_libs::rusqlite::params_from_iter(ids.iter()),
        )?;
        tx.commit()?;
        Ok(rows)
    })
}

pub fn get_bookmark_groups(db: &Db) -> Vec<DBookmarkGroup> {
    db.with_conn(|conn| {
        let mut stmt = match conn.prepare(
            "SELECT id,name,collapsed,sort_order,created_at,updated_at FROM bookmark_groups ORDER BY sort_order ASC, id ASC",
        ) {
            Ok(s) => s,
            Err(_) => return vec![],
        };
        stmt.query_map(params![], row_to_bookmark_group)
            .ok()
            .map(|iter| iter.filter_map(|r| r.ok()).collect())
            .unwrap_or_default()
    })
}

pub fn bookmark_groups_with_counts(db: &Db) -> Vec<(DBookmarkGroup, i32)> {
    db.with_conn(|conn| {
        let Ok(mut stmt) = conn.prepare(
            "SELECT g.id,g.name,g.collapsed,g.sort_order,g.created_at,g.updated_at,
                (SELECT COUNT(*) FROM bookmarks WHERE group_id=g.id)
             FROM bookmark_groups g ORDER BY g.sort_order,g.id",
        ) else {
            return Vec::new();
        };
        stmt.query_map([], |row| Ok((row_to_bookmark_group(row)?, row.get::<_, i64>(6)? as i32)))
            .ok()
            .map(|rows| rows.filter_map(Result::ok).collect())
            .unwrap_or_default()
    })
}

pub fn get_bookmark_group_by_id(db: &Db, id: &str) -> Option<DBookmarkGroup> {
    db.with_conn(|conn| {
        conn.query_row(
            "SELECT id,name,collapsed,sort_order,created_at,updated_at FROM bookmark_groups WHERE id=?",
            params![id],
            row_to_bookmark_group,
        )
        .ok()
    })
}

pub fn insert_bookmark_group(db: &Db, group: &DBookmarkGroup) -> plain_libs::rusqlite::Result<usize> {
    db.with_conn(|conn| insert_bookmark_group_with_conn(conn, group))
}

pub(crate) fn insert_bookmark_group_with_conn(
    conn: &plain_libs::rusqlite::Connection,
    group: &DBookmarkGroup,
) -> plain_libs::rusqlite::Result<usize> {
    conn.execute(
            "INSERT INTO bookmark_groups (id,name,collapsed,sort_order,created_at,updated_at) VALUES (?1,?2,?3,?4,?5,?6)",
            params![
                group.id,
                group.name,
                group.collapsed as i32,
                group.sort_order,
                group.created_at,
                group.updated_at
            ],
        )
}

pub fn update_bookmark_group(db: &Db, group: &DBookmarkGroup) -> plain_libs::rusqlite::Result<usize> {
    db.with_conn(|conn| {
        conn.execute(
            "UPDATE bookmark_groups SET name=?1,collapsed=?2,sort_order=?3,updated_at=?4 WHERE id=?5",
            params![
                group.name,
                group.collapsed as i32,
                group.sort_order,
                group.updated_at,
                group.id
            ],
        )
    })
}

pub fn delete_bookmark_group(db: &Db, id: &str) -> plain_libs::rusqlite::Result<Vec<DBookmark>> {
    db.with_conn(|conn| {
        let tx = conn.unchecked_transaction()?;
        let updated = {
            let mut statement = tx.prepare(&format!(
                "UPDATE bookmarks SET group_id=NULL, updated_at=?1 WHERE group_id=?2 RETURNING {BOOKMARK_COLUMNS}"
            ))?;
            statement.query_map(params![now_iso(), id], row_to_bookmark)?
                .collect::<plain_libs::rusqlite::Result<Vec<_>>>()?
        };
        tx.execute("DELETE FROM bookmark_groups WHERE id=?", params![id])?;
        tx.commit()?;
        Ok(updated)
    })
}

pub fn record_click(db: &Db, id: &str) -> plain_libs::rusqlite::Result<usize> {
    db.with_conn(|conn| conn.execute("UPDATE bookmarks SET click_count=click_count+1,last_clicked_at=?1,updated_at=?1 WHERE id=?2", params![now_iso(), id]))
}

pub fn update_fields(
    db: &Db,
    bookmark: &DBookmark,
    favicon_path: Option<&str>,
) -> plain_libs::rusqlite::Result<Option<(DBookmark, String)>> {
    db.with_conn(|conn| {
        let tx = conn.unchecked_transaction()?;
        let previous_favicon = tx.query_row(
            "SELECT favicon_path FROM bookmarks WHERE id=?1",
            params![bookmark.id],
            |row| row.get::<_, String>(0),
        ).optional()?;
        let Some(previous_favicon) = previous_favicon else {
            return Ok(None);
        };
        tx.execute(
            "UPDATE bookmarks SET url=?1,title=?2,group_id=?3,pinned=?4,sort_order=?5,updated_at=?6,favicon_path=COALESCE(?7,favicon_path) WHERE id=?8",
            params![bookmark.url, bookmark.title, bookmark.group_id, bookmark.pinned, bookmark.sort_order, now_iso(), favicon_path, bookmark.id],
        )?;
        let updated = tx.query_row(
            &format!("SELECT {BOOKMARK_COLUMNS} FROM bookmarks WHERE id=?1"),
            params![bookmark.id],
            row_to_bookmark,
        )?;
        tx.commit()?;
        Ok(Some((updated, previous_favicon)))
    })
}

pub fn update_metadata(
    db: &Db,
    original: &DBookmark,
    title: Option<&str>,
    favicon_path: Option<&str>,
) -> plain_libs::rusqlite::Result<Option<(DBookmark, String)>> {
    db.with_conn(|conn| {
        let tx = conn.unchecked_transaction()?;
        let previous_favicon = tx.query_row(
            "SELECT favicon_path FROM bookmarks WHERE id=?1 AND url=?2",
            params![original.id, original.url],
            |row| row.get::<_, String>(0),
        ).optional()?;
        let Some(previous_favicon) = previous_favicon else {
            return Ok(None);
        };
        tx.execute(
            "UPDATE bookmarks SET title=CASE WHEN title=?1 THEN COALESCE(?2,title) ELSE title END,favicon_path=CASE WHEN favicon_path=?3 THEN COALESCE(?4,favicon_path) ELSE favicon_path END,updated_at=?5 WHERE id=?6 AND url=?7",
            params![original.title, title, original.favicon_path, favicon_path, now_iso(), original.id, original.url],
        )?;
        let row = tx.query_row(&format!("SELECT {BOOKMARK_COLUMNS} FROM bookmarks WHERE id=?1"), [&original.id], row_to_bookmark)?;
        tx.commit()?;
        Ok(Some((row, previous_favicon)))
    })
}

#[cfg(test)]
#[path = "../../../../../tests/plain-rs/unit/infrastructure/db/repositories/bookmark.rs"]
mod tests;
