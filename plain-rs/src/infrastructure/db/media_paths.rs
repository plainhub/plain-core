use plain_libs::rusqlite::{Connection, Result};
use std::{
    collections::HashMap,
    sync::{
        RwLock,
        atomic::{AtomicBool, Ordering},
    },
};

struct Location {
    volume: String,
    path: String,
    photo_name: Option<Box<str>>,
}

impl Location {
    fn read(row: &plain_libs::rusqlite::Row<'_>, volume: String) -> Result<Self> {
        Ok(Self {
            volume,
            path: row.get(2)?,
            photo_name: row.get::<_, Option<String>>(3)?.map(String::into_boxed_str),
        })
    }
}

type Locations = HashMap<String, Location>;
type Volumes = HashMap<String, String>;

struct Snapshot {
    files: Locations,
    volumes: Volumes,
    error: Option<String>,
}

pub(super) struct MediaPaths {
    snapshot: RwLock<Snapshot>,
    files_changed: AtomicBool,
    volumes_changed: AtomicBool,
}

// Session-scoped media links resolve the payload even when the catalog lists it in Trash.
const RESOLVABLE: &str = "kind IN ('IMAGE','VIDEO','AUDIO','DOC') AND missing=0";

// Check availability after the primary-key seek so SQLite cannot select the broad kind index.
static CHANGED_LOCATIONS: std::sync::LazyLock<String> = std::sync::LazyLock::new(|| {
    format!(
        "SELECT d.id,CASE WHEN {RESOLVABLE} THEN f.volume_id END,f.path,CASE WHEN f.volume_id='photos' THEN f.file_name END FROM temp.media_path_changes d LEFT JOIN files f ON f.id=d.id"
    )
});

impl MediaPaths {
    pub(super) fn new(conn: &Connection) -> Result<Self> {
        // REPLACE must fire the delete trigger for displaced media, including path conflicts.
        conn.execute_batch(
            "PRAGMA recursive_triggers=ON;
            PRAGMA main.cache_size=-65536;
            CREATE TEMP TABLE media_path_changes(id TEXT PRIMARY KEY NOT NULL);
            CREATE TEMP TRIGGER media_path_delete AFTER DELETE ON main.files
            WHEN OLD.kind IN ('IMAGE','VIDEO','AUDIO','DOC')
            BEGIN INSERT INTO media_path_changes VALUES(OLD.id) ON CONFLICT(id) DO NOTHING; END;
            CREATE TEMP TRIGGER media_path_insert AFTER INSERT ON main.files
            WHEN NEW.kind IN ('IMAGE','VIDEO','AUDIO','DOC')
            BEGIN INSERT INTO media_path_changes VALUES(NEW.id) ON CONFLICT(id) DO NOTHING; END;
            CREATE TEMP TRIGGER media_path_update AFTER UPDATE ON main.files
            WHEN (OLD.kind IN ('IMAGE','VIDEO','AUDIO','DOC') OR NEW.kind IN ('IMAGE','VIDEO','AUDIO','DOC'))
            AND ((OLD.id,OLD.volume_id,OLD.path,OLD.kind,OLD.missing) IS NOT (NEW.id,NEW.volume_id,NEW.path,NEW.kind,NEW.missing)
                OR (NEW.volume_id='photos' AND OLD.file_name IS NOT NEW.file_name))
            BEGIN
                INSERT INTO media_path_changes VALUES(OLD.id) ON CONFLICT(id) DO NOTHING;
                INSERT INTO media_path_changes VALUES(NEW.id) ON CONFLICT(id) DO NOTHING;
            END;",
        )?;
        let files = conn
            .prepare(&format!(
                "SELECT id,volume_id,path,CASE WHEN volume_id='photos' THEN file_name END FROM files WHERE {RESOLVABLE}"
            ))?
            .query_map([], |row| Ok((row.get(0)?, Location::read(row, row.get(1)?)?)))?
            .collect::<Result<_>>()?;
        Ok(Self {
            snapshot: RwLock::new(Snapshot {
                files,
                volumes: Self::volumes(conn)?,
                error: None,
            }),
            files_changed: false.into(),
            volumes_changed: false.into(),
        })
    }

    fn volumes(conn: &Connection) -> Result<Volumes> {
        conn.prepare("SELECT id,path FROM volumes WHERE is_available=1")?
            .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?
            .collect()
    }

    pub(super) fn changed(&self, database: &str, table: &str) {
        match (database, table) {
            ("temp", "media_path_changes") => self.files_changed.store(true, Ordering::Release),
            ("main", "volumes") => self.volumes_changed.store(true, Ordering::Release),
            _ => {}
        }
    }

    pub(super) fn publish(&self, conn: &Connection) {
        let files = self.files_changed.load(Ordering::Acquire);
        let volumes = self.volumes_changed.load(Ordering::Acquire);
        if !(files || volumes) || !conn.is_autocommit() {
            return;
        }
        let result = (|| -> Result<()> {
            let roots = volumes.then(|| Self::volumes(conn)).transpose()?;
            let mut delta = Vec::new();
            if files {
                let mut stmt = conn.prepare_cached(&CHANGED_LOCATIONS)?;
                let mut rows = stmt.query([])?;
                while let Some(row) = rows.next()? {
                    let volume: Option<String> = row.get(1)?;
                    delta.push((
                        row.get::<_, String>(0)?,
                        volume.map(|volume| Location::read(row, volume)).transpose()?,
                    ));
                }
                drop(rows);
                conn.execute("DELETE FROM temp.media_path_changes", [])?;
            }
            let mut view = self.snapshot.write().unwrap();
            if let Some(roots) = roots {
                view.volumes = roots;
            }
            for (id, location) in delta {
                match location {
                    Some(location) => {
                        view.files.insert(id, location);
                    }
                    None => {
                        view.files.remove(&id);
                    }
                }
            }
            view.error = None;
            self.files_changed.store(false, Ordering::Release);
            self.volumes_changed.store(false, Ordering::Release);
            Ok(())
        })();
        if let Err(error) = result {
            log::error!("Cannot publish media paths: {error}");
            self.snapshot.write().unwrap().error = Some(error.to_string());
        }
    }

    fn resolve(&self, id: &str) -> plain_libs::anyhow::Result<(String, Option<String>)> {
        let view = self.snapshot.read().unwrap();
        if let Some(error) = &view.error {
            plain_libs::anyhow::bail!("{error}");
        }
        let Location { volume, path, photo_name } = view
            .files
            .get(id)
            .ok_or_else(|| plain_libs::anyhow::anyhow!("Media unavailable"))?;
        let root = view
            .volumes
            .get(volume)
            .ok_or_else(|| plain_libs::anyhow::anyhow!("Media unavailable"))?;
        let path = if root.ends_with('/') {
            format!("{root}{path}")
        } else {
            format!("{root}/{path}")
        };
        Ok((path, photo_name.as_deref().map(str::to_owned)))
    }
}

impl super::Db {
    pub(crate) fn media_resource_location(&self, id: &str) -> plain_libs::anyhow::Result<(String, Option<String>)> {
        self.1.media_paths.resolve(id)
    }
}

#[cfg(test)]
#[path = "../../../../tests/plain-rs/unit/infrastructure/db/media_paths.rs"]
mod tests;
