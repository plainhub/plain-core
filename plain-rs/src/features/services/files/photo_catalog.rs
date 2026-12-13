use crate::infrastructure::{db::Db, host::bridge::Host};
use serde::Deserialize;
use plain_libs::serde_json::json;

mod sizes;

const ID_PREFIX: &str = "photos:";

pub(super) fn system_id(id: &str) -> Option<&str> {
    id.strip_prefix(ID_PREFIX)
}

pub(super) async fn delete_assets(host: &Host, ids: &[String]) -> Result<bool, String> {
    let photos: Vec<_> = ids.iter().filter_map(|id| system_id(id)).collect();
    if photos.is_empty() {
        return Ok(true);
    }
    host.call_wait("deletePhotoAssets", json!({"ids":photos})).await?
        .as_bool().ok_or_else(|| "Invalid system photo deletion receipt".into())
}

#[derive(Default)]
pub struct PhotoCatalog {
    snapshot: tokio::sync::Mutex<Option<(u64, String, usize)>>,
    sizes: sizes::Sizes,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Asset {
    id: String,
    name: String,
    media_type: i32,
    duration_ms: i64,
    width: i32,
    height: i32,
    created_at: String,
    updated_at: String,
    favorite: bool,
}

#[derive(Deserialize)]
struct Snapshot {
    revision: String,
    total: usize,
}

impl PhotoCatalog {
    pub fn schedule_sizes(&self, state: &crate::runtime::Runtime, rows: &[plain_libs::serde_json::Value]) {
        self.sizes.schedule(state, rows);
    }

    pub async fn sync(&self, db: &Db, host: &Host) -> Result<(), String> {
        let mut current = self.snapshot.lock().await;
        let generation = host.generation().ok_or("host disconnected")?;
        'refresh: for _ in 0..3 {
            let snapshot: Snapshot =
                plain_libs::serde_json::from_value(host.call("photoCatalogSnapshot", json!({})).await?)
                    .map_err(|error| error.to_string())?;
            if current.as_ref() == Some(&(generation, snapshot.revision.clone(), snapshot.total)) {
                return Ok(());
            }
            let mut assets = Vec::new();
            for offset in (0..snapshot.total).step_by(128) {
                let page: Option<Vec<Asset>> = plain_libs::serde_json::from_value(
                    host.call(
                        "photoCatalogPage",
                        json!({
                            "revision": snapshot.revision, "offset": offset, "limit": 128
                        }),
                    )
                    .await?,
                )
                .map_err(|error| error.to_string())?;
                let Some(page) = page else {
                    continue 'refresh;
                };
                if page.len() != 128.min(snapshot.total - offset) {
                    return Err("Unexpected photo catalog page length".into());
                }
                assets.extend(page);
            }
            let verified = host.call("photoCatalogVerify", json!({"revision": snapshot.revision}))
                .await?
                .as_bool()
                .ok_or("Invalid photo catalog verification reply")?;
            if !verified {
                continue;
            }
            if !host.is_current(generation) {
                return Err("host disconnected".into());
            }
            replace(db, &assets).map_err(|error| error.to_string())?;
            *current = Some((generation, snapshot.revision, snapshot.total));
            return Ok(());
        }
        Err("Photo library changed while loading. Please try again.".into())
    }
}

/// Record the exact length only if the resource still belongs to the same
/// catalog revision and hasn't been removed or replaced in the meantime.
pub async fn open_resource(
    db: &Db,
    resources: &crate::infrastructure::host::resources::NativeResources,
    path: &str,
    stop: tokio::sync::watch::Receiver<bool>,
) -> Result<crate::infrastructure::host::resource_stream::NativeResourceFile, String> {
    let path_id = path.strip_prefix("ph://").ok_or("Photo resource URI required")?;
    let revision = pending_revision(db, path_id);
    let file = resources.read_file(path, stop).await?;
    if let Some(revision) = revision.filter(|_| file.length > 0) {
        save_size(db, path_id, &revision, file.length);
    }
    Ok(file)
}

fn pending_revision(db: &Db, path_id: &str) -> Option<String> {
    use plain_libs::rusqlite::OptionalExtension;
    db.with_conn(|conn| {
        conn.query_row(
            "SELECT updated_at FROM files WHERE volume_id='photos' AND path=?1 AND missing=0 AND size_bytes=0",
            [path_id],
            |row| row.get::<_, String>(0),
        ).optional()
    }).unwrap_or_else(|error| {
        log::warn!("Could not read photo revision for byte length: {error}");
        None
    })
}

fn save_size(db: &Db, path_id: &str, revision: &str, length: i64) -> bool {
    use plain_libs::rusqlite::params;
    db.with_conn(|conn| conn.execute(
        "UPDATE files SET size_bytes=?1 WHERE volume_id='photos' AND path=?2 AND updated_at=?3 AND missing=0 AND size_bytes=0",
        params![length, path_id, revision],
    )).map(|updated| updated > 0).unwrap_or_else(|error| {
        log::warn!("Could not store photo byte length: {error}");
        false
    })
}

fn replace(db: &Db, assets: &[Asset]) -> plain_libs::rusqlite::Result<()> {
    for asset in assets {
        if asset.id.is_empty()
            || asset.id.contains(['\\', '\0'])
            || asset
                .id
                .split('/')
                .any(|part| part.is_empty() || part == "." || part == "..")
            || !matches!(asset.media_type, 1 | 2)
            || asset.duration_ms < 0
            || asset.width < 0
            || asset.height < 0
        {
            return Err(plain_libs::rusqlite::Error::InvalidQuery);
        }
    }
    db.with_conn(|conn| {
        let tx = conn.unchecked_transaction()?;
        tx.execute("INSERT INTO volumes(id,identity,path,is_available) VALUES('photos','photos','ph://',1) ON CONFLICT(identity) DO UPDATE SET is_available=1", [])?;
        tx.execute("UPDATE files SET missing=1 WHERE volume_id='photos'", [])?;
        for batch in assets.chunks(500) {
            let rows = batch.iter().map(|a| {
                let created = plain_libs::utils::dbtime::normalize(&a.created_at).map_err(|_| plain_libs::rusqlite::Error::InvalidQuery)?;
                let updated = plain_libs::utils::dbtime::normalize(&a.updated_at).map_err(|_| plain_libs::rusqlite::Error::InvalidQuery)?;
                let kind = if a.media_type == 1 { "IMAGE" } else { "VIDEO" };
                Ok((format!("{ID_PREFIX}{}",a.id),&a.id,&a.name,created,updated,a.width,a.height,a.favorite,kind,a.duration_ms,plain_libs::utils::mime::mime_from_ext(&a.name)))
            }).collect::<plain_libs::rusqlite::Result<Vec<_>>>()?;
            let count=tx.execute("INSERT INTO files(id,volume_id,path,file_name,kind,size_bytes,created_at,updated_at,width,height,taken_at,title,favorited,duration_ms,mime_type)
                SELECT value->>0,'photos',value->>1,value->>2,value->>8,0,value->>3,value->>4,value->>5,value->>6,value->>3,value->>2,value->>7,value->>9,value->>10 FROM json_each(?) WHERE true
                ON CONFLICT(id) DO UPDATE SET file_name=excluded.file_name,created_at=excluded.created_at,taken_at=excluded.taken_at,
                size_bytes=CASE WHEN files.updated_at=excluded.updated_at THEN files.size_bytes ELSE 0 END,
                updated_at=excluded.updated_at,width=excluded.width,height=excluded.height,title=excluded.title,favorited=excluded.favorited,
                kind=excluded.kind,duration_ms=excluded.duration_ms,mime_type=excluded.mime_type,missing=0,indexed=1
                WHERE files.volume_id='photos' AND files.path=excluded.path",[crate::infrastructure::db::json_param(&rows)?])?;
            if count!=batch.len() { return Err(plain_libs::rusqlite::Error::InvalidQuery); }
        }
        tx.commit()
    })
}

#[cfg(test)]
#[path = "../../../../../tests/plain-rs/unit/features/services/files/photo_catalog.rs"]
mod tests;
