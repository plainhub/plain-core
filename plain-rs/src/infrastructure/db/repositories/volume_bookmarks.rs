use super::files::sql_error;
use crate::features::record_id;
use crate::infrastructure::db::Db;
use plain_libs::rusqlite::{Error, OptionalExtension, Result, Row, params};
use std::path::Path;

#[derive(Debug, PartialEq, Eq)]
pub struct VolumeBookmark {
    pub id: String,
    pub path: String,
    pub alias: String,
    pub bookmark: Vec<u8>,
}

impl VolumeBookmark {
    fn from_row(row: &Row<'_>) -> Result<Self> {
        Ok(Self {
            id: row.get(0)?,
            path: row.get(1)?,
            alias: row.get(2)?,
            bookmark: row.get(3)?,
        })
    }
}

impl Db {
    pub fn volume_bookmarks(&self) -> Result<Vec<VolumeBookmark>> {
        self.with_conn(|conn| {
            conn.prepare("SELECT id,path,alias,bookmark FROM volumes WHERE bookmark IS NOT NULL ORDER BY rowid")?
                .query_map([], VolumeBookmark::from_row)?
                .collect()
        })
    }

    pub fn save_volume_bookmark(
        &self,
        id: Option<&str>,
        path: &str,
        bookmark: &[u8],
    ) -> Result<VolumeBookmark> {
        if !Path::new(path).is_absolute() || path.contains('\0') || bookmark.is_empty() {
            return Err(sql_error(
                "An absolute folder path and a nonempty bookmark are required",
            ));
        }
        self.with_conn(|conn| {
            let tx = conn.transaction()?;
            let existing = match id {
                Some(id) => Some(id.to_owned()),
                None => tx
                    .query_row(
                        "SELECT id FROM volumes WHERE path=?1 AND bookmark IS NOT NULL ORDER BY rowid LIMIT 1",
                        [path],
                        |row| row.get(0),
                    )
                    .optional()?,
            };
            let saved = if let Some(id) = existing {
                tx.query_row(
                    "UPDATE volumes SET path=?1,bookmark=?2,is_available=1 WHERE id=?3 AND bookmark IS NOT NULL
                     RETURNING id,path,alias,bookmark",
                    params![path, bookmark, id],
                    VolumeBookmark::from_row,
                )?
            } else {
                let id = record_id::generate();
                tx.query_row(
                    "INSERT INTO volumes(id,identity,path,is_available,bookmark) VALUES(?1,?2,?3,1,?4)
                     RETURNING id,path,alias,bookmark",
                    params![id, format!("bookmark:{id}"), path, bookmark],
                    VolumeBookmark::from_row,
                )?
            };
            tx.commit()?;
            Ok(saved)
        })
    }

    pub fn set_volume_bookmark_alias(&self, id: &str, alias: &str) -> Result<String> {
        let alias = alias.trim();
        if alias.is_empty() {
            return Err(sql_error("Folder alias must not be empty"));
        }
        self.with_conn(|conn| {
            let changed = conn.execute(
                "UPDATE volumes SET alias=?1 WHERE id=?2 AND bookmark IS NOT NULL",
                params![alias, id],
            )?;
            if changed == 0 {
                return Err(Error::QueryReturnedNoRows);
            }
            Ok(alias.into())
        })
    }

    pub fn delete_volume_bookmark(&self, id: &str) -> Result<bool> {
        self.with_conn(|conn| {
            Ok(conn.execute(
                "DELETE FROM volumes WHERE id=?1 AND bookmark IS NOT NULL",
                [id],
            )? != 0)
        })
    }
}

#[cfg(test)]
#[path = "../../../../../tests/plain-rs/unit/infrastructure/db/repositories/volume_bookmarks.rs"]
mod tests;
