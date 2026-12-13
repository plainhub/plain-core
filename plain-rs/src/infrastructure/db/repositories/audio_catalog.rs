use crate::features::media::audio::queue::AudioTrack;
use crate::infrastructure::db::Db;
use plain_libs::rusqlite::{Connection, OptionalExtension, params};

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AudioMedia {
    #[serde(rename = "mediaId")]
    pub file_id: Option<String>,
    #[serde(default)]
    pub aliases: Vec<String>,
    pub size_bytes: Option<i64>,
    pub updated_at: Option<String>,
    #[serde(flatten)]
    pub track: AudioTrack,
}

pub(crate) fn init(conn: &Connection) -> plain_libs::rusqlite::Result<()> {
    conn.execute_batch(
        "CREATE TEMP TABLE platform_audio_media (
            file_id TEXT NOT NULL PRIMARY KEY,path TEXT NOT NULL UNIQUE,
            title TEXT NOT NULL,artist TEXT NOT NULL,duration_ms INTEGER NOT NULL,size_bytes INTEGER,updated_at TEXT
        );
        CREATE TEMP TABLE platform_audio_aliases(path TEXT NOT NULL PRIMARY KEY,file_id TEXT NOT NULL);
        CREATE TEMP TABLE platform_audio_catalog (enabled INTEGER NOT NULL);
        CREATE TEMP VIEW audio_media AS
            SELECT file_id,path,title,artist,duration_ms FROM platform_audio_media
            UNION ALL
            SELECT id,path,title,artist,duration_ms FROM file_catalog
            WHERE kind='AUDIO' AND trashed_at IS NULL AND missing=0 AND indexed=1 AND is_available=1 AND NOT EXISTS(SELECT 1 FROM platform_audio_catalog);",
    )
}

impl Db {
    pub fn audio_restore_needed(&self) -> bool {
        self.audio().restore_needed()
    }

    pub fn use_platform_audio_catalog(&self) -> plain_libs::rusqlite::Result<()> {
        self.with_conn(|conn| conn.execute("INSERT INTO platform_audio_catalog(enabled) SELECT 1 WHERE NOT EXISTS(SELECT 1 FROM platform_audio_catalog)", []).map(|_| ()))
    }

    pub fn audio_current_file_id(&self) -> Option<String> {
        self.audio().read(|state| state.current_file_id.clone())
    }

    pub fn audio_reference_ids(&self) -> plain_libs::rusqlite::Result<Vec<String>> {
        let mut ids = self.with_conn(|conn| {
            conn.prepare("SELECT file_id FROM audio_queue_items UNION SELECT file_id FROM audio_playlist_items UNION SELECT file_id FROM media_play_history WHERE media_type='AUDIO'")?
                .query_map([], |row| row.get(0))?.collect::<plain_libs::rusqlite::Result<Vec<String>>>()
        })?;
        if let Some(id) = self.audio_current_file_id().filter(|id| !ids.contains(id)) {
            ids.push(id);
        }
        Ok(ids)
    }

    pub fn forget_platform_audio_paths(&self, paths: &[String]) -> plain_libs::rusqlite::Result<()> {
        self.with_conn(|conn| {
            let paths=plain_libs::serde_json::to_string(paths).map_err(|error|plain_libs::rusqlite::Error::ToSqlConversionFailure(Box::new(error)))?;
            let tx=conn.unchecked_transaction()?;
            tx.execute("DELETE FROM platform_audio_aliases WHERE path IN (SELECT value FROM json_each(?1))",[&paths])?;
            tx.execute("DELETE FROM platform_audio_media WHERE path IN (SELECT value FROM json_each(?1))",[&paths])?;
            tx.commit()
        })
    }

    pub fn cache_platform_audio(&self, rows: &[AudioMedia], replace: bool) -> plain_libs::rusqlite::Result<()> {
        self.with_conn(|conn| {
            let tx = conn.unchecked_transaction()?;
            if replace { tx.execute("DELETE FROM platform_audio_media", [])?; }
            let tracks: Vec<_> = rows.iter().filter_map(|r| Some((r.file_id.as_ref().filter(|id| !id.is_empty())?,
                &r.track.path,&r.track.title,&r.track.artist,r.track.duration_ms,r.size_bytes,&r.updated_at))).collect();
            tx.execute("INSERT INTO platform_audio_media(file_id,path,title,artist,duration_ms,size_bytes,updated_at)
                SELECT value->>0,value->>1,value->>2,value->>3,value->>4,value->>5,value->>6 FROM json_each(?) WHERE true
                ON CONFLICT(file_id) DO UPDATE SET path=excluded.path,title=excluded.title,artist=excluded.artist,duration_ms=excluded.duration_ms,size_bytes=excluded.size_bytes,updated_at=excluded.updated_at",
                [crate::infrastructure::db::json_param(&tracks)?])?;
            let aliases: Vec<_> = rows.iter().filter_map(|r| r.file_id.as_ref().filter(|id| !id.is_empty()).map(|id| (id,&r.aliases)))
                .flat_map(|(id,paths)| paths.iter().map(move |path| (path,id))).collect();
            tx.execute("INSERT INTO platform_audio_aliases(path,file_id) SELECT value->>0,value->>1 FROM json_each(?) WHERE true
                ON CONFLICT(path) DO UPDATE SET file_id=excluded.file_id",[crate::infrastructure::db::json_param(&aliases)?])?;
            tx.commit()
        })
    }

    pub fn update_platform_audio_metadata(&self, track: &AudioTrack) -> plain_libs::rusqlite::Result<usize> {
        self.with_conn(|conn| {
            conn.execute(
            "UPDATE platform_audio_media SET title=?1,artist=?2,duration_ms=?3 WHERE file_id=?4",
            params![track.title, track.artist, track.duration_ms, track.file_id],
        )
        })
    }

    pub fn restore_audio_current(&self) -> crate::infrastructure::error::DomainResult<()> {
        let Some(id) = self.audio_current_file_id() else {
            if self.audio().restore_needed() {
                self.audio().restore(None, String::new())?;
            }
            return Ok(());
        };
        let path = self.with_conn(|conn| {
            conn.query_row(
                "SELECT path FROM audio_media WHERE file_id=?1",
                [&id],
                |row| row.get::<_, String>(0),
            )
            .optional()
        })?;
        if let Some(path) = path {
            self.audio().restore(Some(&id), path)?;
        }
        Ok(())
    }
}

#[cfg(test)]
#[path = "../../../../../tests/plain-rs/unit/infrastructure/db/repositories/audio_catalog.rs"]
mod tests;
