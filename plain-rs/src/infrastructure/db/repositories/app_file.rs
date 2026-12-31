use plain_libs::rusqlite::{OptionalExtension, params};

use crate::infrastructure::db::DAppFile;
use crate::infrastructure::db::Db;

const APP_FILE_COLS: &str =
    "id,size_bytes,mime_type,real_path,ref_count,weak_hash,created_at,updated_at";

fn row_to_app_file(row: &plain_libs::rusqlite::Row<'_>) -> plain_libs::rusqlite::Result<DAppFile> {
    Ok(DAppFile {
        id: row.get(0)?,
        size_bytes: row.get(1)?,
        mime_type: row.get(2)?,
        real_path: row.get(3)?,
        ref_count: row.get(4)?,
        weak_hash: row.get(5)?,
        created_at: row.get(6)?,
        updated_at: row.get(7)?,
    })
}

impl Db {
    pub fn attachment_names(
        &self,
        files: &[DAppFile],
    ) -> plain_libs::rusqlite::Result<std::collections::HashMap<String, String>> {
        if files.is_empty() {
            return Ok(std::collections::HashMap::new());
        }
        let ids = files
            .iter()
            .map(|file| file.id.as_str())
            .collect::<Vec<_>>();
        self.with_conn(|conn| {
            conn.prepare(
                "WITH attachments AS (
                    SELECT c.created_at, c.rowid AS chat_row, item.key AS position,
                           item.value->>'$.attachment.uri' AS uri,
                           item.value->>'$.attachment.fileName' AS name
                    FROM chats c CROSS JOIN json_each(
                        CASE WHEN json_valid(c.content) THEN c.content END, '$.value.items'
                    ) item
                    WHERE item.type='object' AND typeof(item.key)='integer'
                      AND json_type(item.value,'$.attachment.fileName')='text'
                ), matches AS (
                    SELECT substr(uri,5,instr(substr(uri,5)||'.','.')-1) AS file_id,
                           name, created_at, chat_row, position
                    FROM attachments
                    WHERE substr(uri,1,4)='fid:' AND name<>''
                ), ranked AS (
                    SELECT file_id, name, row_number() OVER (
                        PARTITION BY file_id ORDER BY created_at DESC, chat_row, position
                    ) AS rank
                    FROM matches WHERE file_id IN (SELECT value FROM json_each(?1))
                )
                SELECT file_id, name FROM ranked WHERE rank=1",
            )?
            .query_map([crate::infrastructure::db::json_param(&ids)?], |row| {
                Ok((row.get(0)?, row.get(1)?))
            })?
            .collect()
        })
    }

    pub(crate) fn app_files_by_ids(&self, ids:&[&str]) -> plain_libs::rusqlite::Result<Vec<DAppFile>> {
        self.with_conn(|c| c.prepare("SELECT f.id,f.size_bytes,f.mime_type,f.real_path,f.ref_count,f.weak_hash,f.created_at,f.updated_at
            FROM json_each(?) j CROSS JOIN app_files f ON f.id=j.value ORDER BY j.key")?
            .query_map([crate::infrastructure::db::json_param(ids)?],row_to_app_file)?.collect())
    }

    pub fn app_file_get(&self, id: &str) -> plain_libs::rusqlite::Result<Option<DAppFile>> {
        self.with_conn(|conn| {
            conn.query_row(
                &format!("SELECT {APP_FILE_COLS} FROM app_files WHERE id=?1"),
                params![id],
                row_to_app_file,
            )
            .optional()
        })
    }

    pub fn app_file_insert(&self, file: &DAppFile) -> plain_libs::rusqlite::Result<()> {
        self.with_conn(|conn| conn.execute(
            "INSERT INTO app_files (id,size_bytes,mime_type,real_path,ref_count,weak_hash,created_at,updated_at) VALUES (?1,?2,?3,?4,?5,?6,?7,?8)",
            params![file.id,file.size_bytes,file.mime_type,file.real_path,file.ref_count,file.weak_hash,plain_libs::utils::dbtime::normalize(&file.created_at)?,plain_libs::utils::dbtime::normalize(&file.updated_at)?]).map(|_| ()))
    }

    pub fn app_file_retain(&self, id: &str) -> plain_libs::rusqlite::Result<()> {
        self.with_conn(|conn| {
            let affected = conn.execute(
                "UPDATE app_files SET ref_count=ref_count+1,updated_at=?1 WHERE id=?2",
                params![crate::infrastructure::db::now_iso(), id],
            )?;
            if affected == 0 {
                return Err(plain_libs::rusqlite::Error::QueryReturnedNoRows);
            }
            Ok(())
        })
    }

    pub fn app_file_items(
        &self,
        offset: i32,
        limit: i32,
        query: &str,
    ) -> plain_libs::rusqlite::Result<Vec<DAppFile>> {
        let text = plain_libs::utils::search_dsl::field_value(query, "text").unwrap_or_default();
        let pattern = format!(
            "%{}%",
            text.trim()
                .replace('\\', "\\\\")
                .replace('%', "\\%")
                .replace('_', "\\_")
        );
        self.with_conn(|conn| {
            let mut stmt = conn.prepare(&format!("SELECT {APP_FILE_COLS} FROM app_files WHERE real_path LIKE ?1 ESCAPE '\\' ORDER BY created_at DESC,id LIMIT ?2 OFFSET ?3"))?;
            stmt.query_map(params![pattern,limit.max(0),offset.max(0)],row_to_app_file)?.collect()
        })
    }

    pub fn app_file_count(&self, query: &str) -> plain_libs::rusqlite::Result<i32> {
        let text = plain_libs::utils::search_dsl::field_value(query, "text").unwrap_or_default();
        let pattern = format!(
            "%{}%",
            text.trim()
                .replace('\\', "\\\\")
                .replace('%', "\\%")
                .replace('_', "\\_")
        );
        self.with_conn(|conn| {
            conn.query_row(
                "SELECT COUNT(*) FROM app_files WHERE real_path LIKE ?1 ESCAPE '\\'",
                params![pattern],
                |row| row.get(0),
            )
        })
    }

    pub fn get_app_file(&self, id: &str) -> Option<DAppFile> {
        let conn = self.connection();
        conn.query_row(
            &format!("SELECT {APP_FILE_COLS} FROM app_files WHERE id=?"),
            params![id],
            row_to_app_file,
        )
        .ok()
    }

    pub fn find_app_files_by_weak(&self, size: i64, weak_hash: &str) -> Vec<DAppFile> {
        let conn = self.connection();
        let mut stmt = match conn.prepare(&format!(
            "SELECT {APP_FILE_COLS} FROM app_files WHERE size_bytes=? AND weak_hash=?"
        )) {
            Ok(s) => s,
            Err(_) => return vec![],
        };
        stmt.query_map(params![size, weak_hash], row_to_app_file)
            .ok()
            .map(|iter| iter.filter_map(|r| r.ok()).collect())
            .unwrap_or_default()
    }

    pub fn insert_app_file(&self, f: &DAppFile) -> plain_libs::rusqlite::Result<()> {
        let conn = self.connection();
        conn.execute(
            "INSERT OR IGNORE INTO app_files \
             (id,size_bytes,mime_type,real_path,ref_count,weak_hash,created_at,updated_at) \
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8)",
            params![
                f.id,
                f.size_bytes,
                f.mime_type,
                f.real_path,
                f.ref_count,
                f.weak_hash,
                plain_libs::utils::dbtime::normalize(&f.created_at)?,
                plain_libs::utils::dbtime::normalize(&f.updated_at)?
            ],
        )
        .map(|_| ())
    }

    pub fn increment_app_file_ref(&self, id: &str) {
        let conn = self.connection();
        let _ = conn.execute(
            "UPDATE app_files SET ref_count=ref_count+1 WHERE id=?",
            params![id],
        );
    }

    pub fn decrement_app_file_ref(&self, id: &str) -> i32 {
        {
            let conn = self.connection();
            let _ = conn.execute(
                "UPDATE app_files SET ref_count=ref_count-1 WHERE id=?",
                params![id],
            );
        }
        let conn = self.connection();
        conn.query_row(
            "SELECT ref_count FROM app_files WHERE id=?",
            params![id],
            |r| r.get(0),
        )
        .unwrap_or(0)
    }

    pub fn delete_app_file(&self, id: &str) {
        let conn = self.connection();
        let _ = conn.execute("DELETE FROM app_files WHERE id=?", params![id]);
    }

    pub fn get_app_file_page(&self, limit: i32, offset: i32) -> Vec<DAppFile> {
        let conn = self.connection();
        let mut stmt = match conn.prepare(&format!(
            "SELECT {APP_FILE_COLS} FROM app_files ORDER BY created_at DESC LIMIT ?1 OFFSET ?2"
        )) {
            Ok(s) => s,
            Err(_) => return vec![],
        };
        stmt.query_map(params![limit, offset], row_to_app_file)
            .ok()
            .map(|iter| iter.filter_map(|r| r.ok()).collect())
            .unwrap_or_default()
    }

    pub fn get_all_app_files(&self) -> Vec<DAppFile> {
        let conn = self.connection();
        let mut stmt = match conn.prepare(&format!(
            "SELECT {APP_FILE_COLS} FROM app_files ORDER BY created_at DESC"
        )) {
            Ok(s) => s,
            Err(_) => return vec![],
        };
        stmt.query_map(params![], row_to_app_file)
            .ok()
            .map(|iter| iter.filter_map(|r| r.ok()).collect())
            .unwrap_or_default()
    }

    pub fn count_app_files(&self) -> i32 {
        let conn = self.connection();
        conn.query_row("SELECT COUNT(*) FROM app_files", params![], |r| {
            r.get::<_, i64>(0)
        })
        .unwrap_or(0) as i32
    }
}
