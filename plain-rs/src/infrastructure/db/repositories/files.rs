use crate::infrastructure::db::{Db,json_param};
use crate::infrastructure::db::FileKind;
use crate::infrastructure::db::FileRow;
use crate::infrastructure::db::VolumeRow;
use plain_libs::platform::volumes;
use plain_libs::platform::volumes::Location;
use plain_libs::platform::volumes::Volume;
use plain_libs::rusqlite::{Connection, OptionalExtension, params};
use std::collections::HashMap;
use std::path::{Component, Path};

mod paths;
mod trash_update;
pub(crate) use paths::{CatalogPath, catalog_at_paths, catalog_under_path, path_ranges, volume_paths, volume_prefix};

pub const COLUMNS: &str = "id,volume_id,path,file_name,kind,file_identity,mime_type,size_bytes,created_at,updated_at,missing,favorited,trashed_at,original_path,duration_ms,width,height,rotation,taken_at,title,artist,album,album_artist,indexed";

#[derive(Default)]
pub(crate) struct VolumeAliases {
    pub bookmarks: HashMap<String, String>,
    pub filesystems: HashMap<String, String>,
}

pub fn name_filter(text: &str) -> (String, Vec<String>) {
    if text.contains('\0') {
        return ("0=1".into(), Vec::new());
    }
    let literal = text
        .replace('\\', "\\\\")
        .replace('%', "\\%")
        .replace('_', "\\_");
    let exact = "file_name LIKE '%'||?||'%' ESCAPE '\\'";
    if text.chars().count() < 3 {
        (exact.into(), vec![literal])
    } else {
        (
            format!(
                "file_id IN (SELECT files.id FROM file_names_fts JOIN files ON files.rowid=file_names_fts.rowid WHERE file_names_fts MATCH ?) AND {exact}"
            ),
            vec![format!("\"{}\"", text.replace('"', "\"\"")), literal],
        )
    }
}

pub fn from_row(row: &plain_libs::rusqlite::Row<'_>) -> plain_libs::rusqlite::Result<FileRow> {
    Ok(FileRow {
        id: row.get(0)?,
        volume_id: row.get(1)?,
        path: row.get(2)?,
        file_name: row.get(3)?,
        kind: row.get(4)?,
        file_identity: row.get(5)?,
        mime_type: row.get(6)?,
        size_bytes: row.get(7)?,
        created_at: row.get(8)?,
        updated_at: row.get(9)?,
        missing: row.get(10)?,
        favorited: row.get(11)?,
        trashed_at: row.get(12)?,
        original_path: row.get(13)?,
        duration_ms: row.get(14)?,
        width: row.get(15)?,
        height: row.get(16)?,
        rotation: row.get(17)?,
        taken_at: row.get(18)?,
        title: row.get(19)?,
        artist: row.get(20)?,
        album: row.get(21)?,
        album_artist: row.get(22)?,
        indexed: row.get(23)?,
    })
}

pub(crate) fn sql_error(
    error: impl Into<Box<dyn std::error::Error + Send + Sync>>,
) -> plain_libs::rusqlite::Error {
    plain_libs::rusqlite::Error::ToSqlConversionFailure(error.into())
}

pub fn relative_path(path: &Path) -> plain_libs::rusqlite::Result<String> {
    path.components()
        .map(|part| match part {
            Component::Normal(value) => value
                .to_str()
                .filter(|value| !value.contains(['\\', '\0']))
                .map(str::to_owned)
                .ok_or(plain_libs::rusqlite::Error::InvalidQuery),
            _ => Err(plain_libs::rusqlite::Error::InvalidQuery),
        })
        .collect::<plain_libs::rusqlite::Result<Vec<_>>>()
        .map(|parts| parts.join("/"))
}

fn path_text(path: &Path) -> plain_libs::rusqlite::Result<String> {
    path.to_str()
        .map(str::to_owned)
        .ok_or(plain_libs::rusqlite::Error::InvalidQuery)
}

pub(crate) fn locate(path: &str) -> plain_libs::rusqlite::Result<Location> {
    volumes::locate(Path::new(path)).map_err(|error| sql_error(error.into_boxed_dyn_error()))
}

pub(crate) fn available_location(path: &Path) -> plain_libs::rusqlite::Result<Option<Location>> {
    match volumes::locate(path) {
        Ok(location) => Ok(Some(location)),
        Err(error) if error.is::<volumes::Unavailable>() => Ok(None),
        Err(error) => Err(sql_error(error.into_boxed_dyn_error())),
    }
}

fn current_roots(conn: &Connection, volumes: &[(&str,&Volume)]) -> plain_libs::rusqlite::Result<HashMap<String,bool>> {
    let mut facts = HashMap::new();
    let mut check = HashMap::new();
    for &(id, old) in volumes {
        let current = available_location(&old.path)?;
        let same = current.as_ref().is_some_and(|location| location.volume == *old);
        facts.insert(id.to_owned(),same);
        if !same && current.is_some() { check.insert(id,old); }
    }
    if !check.is_empty() {
        let mut stmt = conn.prepare("SELECT volume_id,path FROM files WHERE volume_id IN (SELECT value FROM json_each(?))")?;
        for row in stmt.query_map([json_param(&check.keys().collect::<Vec<_>>())?], |r| Ok((r.get::<_,String>(0)?,r.get::<_,String>(1)?)))? {
            let (id,path) = row?;
            if let Some(old) = check.get(id.as_str()) && available_location(&old.path.join(path))?.is_some_and(|l| l.volume == **old) {
                check.remove(id.as_str());
                facts.insert(id,true);
                if check.is_empty() { break; }
            }
        }
    }
    Ok(facts)
}

#[derive(Default)]
pub(crate) struct VolumeBindings(HashMap<(String,std::path::PathBuf),(String,std::path::PathBuf)>);

impl VolumeBindings {
    pub fn bind(&mut self, conn: &Connection, location: &Location) -> plain_libs::rusqlite::Result<(String,String)> {
        let key = (location.volume.identity.clone(),location.volume.path.clone());
        if let Some((id,root)) = self.0.get(&key) && let Ok(path) = location.path.strip_prefix(root) {
            return Ok((id.clone(),relative_path(path)?));
        }
        let (id,root) = bind_root(conn,location)?;
        let relative = relative_path(location.path.strip_prefix(&root).map_err(sql_error)?)?;
        self.0.insert(key,(id.clone(),root));
        Ok((id,relative))
    }
}

pub(crate) fn bind_volume(conn: &Connection, location: &Location) -> plain_libs::rusqlite::Result<(String,String)> {
    let (id,root) = bind_root(conn,location)?;
    Ok((id,relative_path(location.path.strip_prefix(root).map_err(sql_error)?)?))
}

fn bind_root(conn: &Connection, location: &Location) -> plain_libs::rusqlite::Result<(String,std::path::PathBuf)> {
    let existing: Option<(String, String)> = conn
        .query_row(
            "SELECT id,path FROM volumes WHERE identity=?1",
            [&location.volume.identity],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()?;
    let candidate = &location.volume.path;
    let (id, root) = if let Some((id, path)) = existing {
        let old = Volume {
            identity: location.volume.identity.clone(),
            path: path.into(),
        };
        let current = old.path == *candidate || current_roots(conn, &[(&id,&old)])?[&id];
        let root = if current && location.path.starts_with(&old.path) {
            old.path
        } else if old.path.starts_with(candidate) && current {
            let prefix = relative_path(old.path.strip_prefix(candidate).map_err(sql_error)?)?;
            let (included, excluded): (String, String) = conn.query_row(
                "SELECT included_dirs,excluded_dirs FROM volumes WHERE id=?1",
                [&id],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )?;
            let rebase = |json: &str| -> plain_libs::rusqlite::Result<String> {
                let directories: Vec<String> = plain_libs::serde_json::from_str(json).map_err(sql_error)?;
                plain_libs::serde_json::to_string(
                    &directories
                        .into_iter()
                        .map(|path| {
                            if path.is_empty() {
                                prefix.clone()
                            } else {
                                format!("{prefix}/{path}")
                            }
                        })
                        .collect::<Vec<_>>(),
                )
                .map_err(sql_error)
            };
            conn.execute(
                "UPDATE volumes SET included_dirs=?1,excluded_dirs=?2 WHERE id=?3",
                params![rebase(&included)?, rebase(&excluded)?, id],
            )?;
            conn.execute(
                "UPDATE files SET path=?1||CASE WHEN path='' THEN '' ELSE '/'||path END,original_path=CASE WHEN original_path IS NULL THEN NULL ELSE ?1||CASE WHEN original_path='' THEN '' ELSE '/'||original_path END END WHERE volume_id=?2",
                params![prefix,id],
            )?;
            candidate.clone()
        } else {
            candidate.clone()
        };
        conn.execute(
            "UPDATE volumes SET path=?1,is_available=1 WHERE id=?2 AND (path IS NOT ?1 OR is_available<>1)",
            params![path_text(&root)?, id],
        )?;
        (id, root)
    } else {
        let id = crate::features::record_id::generate();
        conn.execute(
            "INSERT INTO volumes(id,identity,path,is_available) VALUES(?1,?2,?3,1)",
            params![id, location.volume.identity, path_text(candidate)?],
        )?;
        (id, candidate.clone())
    };
    Ok((id,root))
}

pub(super) struct FileInput {
    pub location: Location,
    pub kind: Option<FileKind>,
    pub identity: Option<String>,
    pub size: Option<i64>,
    pub created: Option<String>,
    pub updated: String,
}

fn file_input(path: &str, file_kind: Option<FileKind>) -> plain_libs::rusqlite::Result<FileInput> {
    let location = locate(path)?;
    let metadata = std::fs::symlink_metadata(&location.path).map_err(sql_error)?;
    let identity = if metadata.file_type().is_symlink() {
        None
    } else {
        plain_libs::utils::file_identity::within_volume_key(&location.path).map_err(sql_error)?
    };
    let kind = if metadata.is_dir() {
        Some(FileKind::Directory)
    } else {
        file_kind
    };
    let created = metadata.created().ok().map(|time| {
        plain_libs::chrono::DateTime::<plain_libs::chrono::Utc>::from(time).to_rfc3339_millis()
    });
    let updated = plain_libs::chrono::DateTime::<plain_libs::chrono::Utc>::from(
        metadata.modified().map_err(sql_error)?,
    )
    .to_rfc3339_millis();
    let size = i64::try_from(metadata.len()).map_err(sql_error)?;
    Ok(FileInput {
        location,
        kind,
        identity,
        size: (kind != Some(FileKind::Directory)).then_some(size),
        created,
        updated,
    })
}

pub(crate) struct ScannedPath {
    pub id: String,
    pub changed: Option<(std::path::PathBuf, FileKind)>,
}

pub(super) struct ScanBatch<'a> {
    id: &'a str,
    records: Vec<ScannedPath>,
}

pub(super) fn upsert(conn: &Connection, inputs: &[FileInput], mut scan: Option<&mut ScanBatch<'_>>) -> plain_libs::rusqlite::Result<Vec<String>> {
    let mut volumes = VolumeBindings::default();
    let mut keys = Vec::with_capacity(inputs.len());
    for input in inputs {
        let (volume,path) = volumes.bind(conn,&input.location)?;
        keys.push((volume,path,&input.identity));
    }
    let encoded = json_param(&keys)?;
    let mut active = HashMap::new();
    let mut candidates = HashMap::new();
    let mut stmt = conn.prepare("SELECT j.key,f.id,f.file_identity,f.kind,f.size_bytes,f.updated_at,
        f.indexed AND f.trashed_at IS NULL AND f.last_seen_scan_id IS NOT NULL
        FROM json_each(?) j CROSS JOIN files f
        ON f.volume_id=j.value->>0 AND f.path=j.value->>1 AND f.missing=0")?;
    let mut matches = stmt.query([&encoded])?;
    let mut unchanged = 0;
    while let Some(row) = matches.next()? {
        let i = row.get::<_, i64>(0)? as usize;
        let id = row.get::<_, String>(1)?;
        let identity = row.get::<_, Option<String>>(2)?;
        let kind = row.get::<_, FileKind>(3)?;
        let input = &inputs[i];
        let reuse = scan.is_some() && row.get::<_, bool>(6)?
            && input.kind == Some(kind) && input.identity == identity
            && input.size == row.get::<_, Option<i64>>(4)?
            && input.updated == row.get::<_, String>(5)?;
        unchanged += usize::from(reuse);
        active.insert(i, (id, identity, kind, reuse));
    }
    drop(matches);
    if unchanged < inputs.len() {
        let mut stmt = conn.prepare("SELECT j.key,f.id,f.path,v.path,f.kind FROM json_each(?) j CROSS JOIN files f
            ON f.volume_id=j.value->>0 AND f.file_identity=j.value->>2 JOIN volumes v ON v.id=f.volume_id WHERE f.trashed_at IS NULL")?;
        for row in stmt.query_map([encoded],|r|Ok((r.get::<_,i64>(0)? as usize,r.get::<_,String>(1)?,r.get::<_,String>(2)?,r.get::<_,String>(3)?,r.get::<_,FileKind>(4)?)))? {
            let (i,id,path,root,kind) = row?;
            candidates.entry(i).and_modify(|entry| *entry=None).or_insert(Some((id,path,root,kind)));
        }
    }
    let mut replaced = Vec::new();
    let mut moved = Vec::new();
    let mut rows = Vec::with_capacity(inputs.len());
    let mut assigned = HashMap::new();
    let mut used = std::collections::HashSet::new();
    for (i,(input,(volume,path,identity))) in inputs.iter().zip(&keys).enumerate() {
        let mut kind = input.kind;
        let mut id = assigned.get(&(volume,path)).cloned().map(|(id,previous)| { kind=kind.or(previous); id });
        if id.is_none() && let Some((existing,old,previous,reuse)) = active.remove(&i) {
            if reuse && let Some(batch) = scan.as_deref_mut() {
                batch.records.push(ScannedPath { id: existing, changed: None });
                continue;
            }
            if old.is_some() && identity.is_some() && &old!=*identity { replaced.push(existing); }
            else { id=Some(existing); kind.get_or_insert(previous); }
        }
        if id.is_none() && let Some(Some((candidate,old,root,previous))) = candidates.remove(&i) && !used.contains(&candidate) {
            if old==*path { id=Some(candidate); }
            else {
                let source = Path::new(&root).join(old);
                match std::fs::symlink_metadata(&source) {
                    Err(e) if e.kind()==std::io::ErrorKind::NotFound => {
                        moved.push((candidate.clone(),path_text(&source)?,path_text(&input.location.path)?));
                        id=Some(candidate);
                    }
                    Err(e) => return Err(sql_error(e)),
                    Ok(_) => (),
                }
            }
            if id.is_some() { kind.get_or_insert(previous); }
        }
        let id = id.unwrap_or_else(crate::features::record_id::generate);
        assigned.insert((volume,path),(id.clone(),kind));
        used.insert(id.clone());
        let name = input.location.path.file_name().and_then(|n|n.to_str()).unwrap_or("");
        let mime = match (input.kind,plain_libs::utils::mime::mime_from_ext(name)) {
            (Some(FileKind::Directory),_) => None,
            (Some(FileKind::File),"video/mp2t") => Some("application/octet-stream"),
            (Some(FileKind::Audio),"video/mp4") => Some("audio/mp4"),
            (_,mime) => Some(mime),
        };
        if let Some(batch) = scan.as_deref_mut() {
            batch.records.push(ScannedPath {
                id: id.clone(),
                changed: input.kind.map(|kind| (input.location.path.clone(), kind)),
            });
        }
        rows.push((id,volume,path,name,kind,identity,input.size,&input.created,&input.updated,mime));
    }
    if rows.is_empty() { return Ok(Vec::new()); }
    if !replaced.is_empty() {
        conn.execute("UPDATE files SET missing=1 WHERE id IN (SELECT value FROM json_each(?))",[json_param(&replaced)?])?;
    }
    let path_update = if moved.is_empty() { "" } else {
        move_references(conn,&moved)?;
        "path=excluded.path,"
    };
    conn.execute(&format!("INSERT INTO files(id,volume_id,path,file_name,kind,file_identity,size_bytes,created_at,updated_at,mime_type,last_seen_scan_id)
        SELECT value->>0,value->>1,value->>2,value->>3,coalesce(value->>4,'FILE'),value->>5,value->>6,value->>7,value->>8,value->>9,
        CASE WHEN value->>4 IN ('FILE','DIRECTORY') THEN ?2 END FROM json_each(?1) WHERE true
        ON CONFLICT(id) DO UPDATE SET {path_update}file_name=excluded.file_name,kind=excluded.kind,
        file_identity=coalesce(excluded.file_identity,files.file_identity),size_bytes=coalesce(excluded.size_bytes,files.size_bytes),
        created_at=coalesce(files.created_at,excluded.created_at),updated_at=excluded.updated_at,missing=0,indexed=1,
        mime_type=excluded.mime_type,last_seen_scan_id=CASE WHEN ?2 IS NULL THEN files.last_seen_scan_id ELSE excluded.last_seen_scan_id END,
        thumb_hash=CASE WHEN files.updated_at IS NOT excluded.updated_at OR files.size_bytes IS NOT coalesce(excluded.size_bytes,files.size_bytes)
        OR files.kind IS NOT excluded.kind OR files.path IS NOT excluded.path OR files.file_identity IS NOT coalesce(excluded.file_identity,files.file_identity)
        THEN NULL ELSE files.thumb_hash END"),params![json_param(&rows)?,scan.map(|batch| batch.id)])?;
    Ok(rows.into_iter().map(|r|r.0).collect())
}

fn move_references(conn:&Connection, moved:&[(String,String,String)]) -> plain_libs::rusqlite::Result<()> {
    let json = json_param(moved)?;
    conn.execute("INSERT INTO tag_relations(tag_id,target_key,created_at)
        SELECT r.tag_id,j.value->>2,r.created_at FROM json_each(?) j JOIN tag_relations r ON r.target_key=j.value->>1
        JOIN tags t ON t.id=r.tag_id WHERE t.type='FILE' AND j.value->>1!=j.value->>2
        ON CONFLICT(tag_id,target_key) DO UPDATE SET created_at=min(tag_relations.created_at,excluded.created_at)",[&json])?;
    conn.execute("DELETE FROM tag_relations WHERE target_key IN (SELECT value->>1 FROM json_each(?) WHERE value->>1!=value->>2)
        AND EXISTS (SELECT 1 FROM tags WHERE id=tag_relations.tag_id AND type='FILE')",[&json])?;
    conn.execute("UPDATE image_embeddings SET path=j.value->>2 FROM json_each(?) j WHERE file_id=j.value->>0",[json])?;
    Ok(())
}

#[derive(Clone, Copy, Debug, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum PathChange {
    Move,
    Trash,
    Restore,
}

#[derive(serde::Serialize, serde::Deserialize)]
struct PendingPathChange {
    source: String,
    destination: String,
    volume_identity: String,
    identity: Option<String>,
    change: PathChange,
}

pub(crate) fn recover_path_changes(conn: &Connection) -> plain_libs::rusqlite::Result<()> {
    let entries=conn.prepare("SELECT key,value FROM key_values WHERE substr(key,1,17)='file_path_change:' ORDER BY key")?
        .query_map([],|row|Ok((row.get::<_,String>(0)?,row.get::<_,String>(1)?)))?
        .collect::<plain_libs::rusqlite::Result<Vec<_>>>()?;
    for (key, value) in entries {
        let pending: PendingPathChange = plain_libs::serde_json::from_str(&value).map_err(sql_error)?;
        let source = Path::new(&pending.source);
        let destination = Path::new(&pending.destination);
        if !source.is_absolute() || !destination.is_absolute() {
            return Err(plain_libs::rusqlite::Error::InvalidQuery);
        }
        let source_volume = locate(&pending.source)?.volume.identity;
        let destination_volume = locate(&pending.destination)?.volume.identity;
        match plain_libs::utils::file_identity::within_volume_entry_key(source) {
            Ok(Some(identity)) if Some(identity.as_str()) == pending.identity.as_deref() => {
                if source_volume != pending.volume_identity {
                    return Err(plain_libs::rusqlite::Error::InvalidQuery);
                }
                conn.execute("DELETE FROM key_values WHERE key=?1", [key])?;
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                match plain_libs::utils::file_identity::within_volume_entry_key(destination) {
                    Ok(Some(identity))
                        if Some(identity.as_str()) == pending.identity.as_deref() =>
                    {
                        if destination_volume != pending.volume_identity {
                            return Err(plain_libs::rusqlite::Error::InvalidQuery);
                        }
                        let tx = conn.unchecked_transaction()?;
                        change_paths(&tx, &pending.source, &pending.destination, pending.change, true)?;
                        tx.execute("DELETE FROM key_values WHERE key=?1", [key])?;
                        tx.commit()?;
                    }
                    Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
                    Err(error) => return Err(sql_error(error)),
                    _ => return Err(plain_libs::rusqlite::Error::InvalidQuery),
                }
            }
            Err(error) => return Err(sql_error(error)),
            _ => return Err(plain_libs::rusqlite::Error::InvalidQuery),
        }
    }
    Ok(())
}

pub(crate) enum PathUpdate {
    Directory(Vec<FileKind>),
    Individual(Vec<CatalogPath>),
}

fn change_paths(
    conn: &Connection,
    source: &str,
    destination: &str,
    change: PathChange,
    renamed: bool,
) -> plain_libs::rusqlite::Result<PathUpdate> {
    if renamed
        && let Some(kinds) = trash_update::update_directory(conn, source, destination, change)?
    {
        return Ok(PathUpdate::Directory(kinds));
    }
    let source_key = plain_libs::utils::file_path::index_text(source);
    let mut rows = catalog_under_path(conn, &source_key)?;
    rows.sort_unstable_by(|left, right| left.id.cmp(&right.id));
    let now = plain_libs::utils::dbtime::now_iso();
    let mut volumes = VolumeBindings::default();
    let mut moved = Vec::new();
    let mut updates = Vec::new();
    for row in rows.iter().filter(|row| !row.missing) {
        let id = &row.id;
        let absolute = &row.path;
        let suffix = Path::new(absolute)
            .strip_prefix(&source_key)
            .map_err(sql_error)?;
        let target = if suffix.as_os_str().is_empty() {
            Path::new(destination).to_owned()
        } else {
            Path::new(destination).join(suffix)
        };
        let location = locate(target.to_str().ok_or(plain_libs::rusqlite::Error::InvalidQuery)?)?;
        let (volume_id, path) = volumes.bind(conn, &location)?;
        let identity = if std::fs::symlink_metadata(&target)
            .map_err(sql_error)?
            .file_type()
            .is_symlink()
        {
            None
        } else {
            plain_libs::utils::file_identity::within_volume_key(&target).map_err(sql_error)?
        };
        let name = target
            .file_name()
            .and_then(|name| name.to_str())
            .ok_or(plain_libs::rusqlite::Error::InvalidQuery)?;
        moved.push((id.clone(),absolute.clone(),path_text(&location.path)?));
        updates.push((id,volume_id,path,name.to_owned(),identity));
    }
    if !updates.is_empty() {
        move_references(conn,&moved)?;
        let values = json_param(&updates)?;
        conn.execute("UPDATE files SET missing=1 WHERE id IN (SELECT f.id FROM json_each(?) j
            CROSS JOIN files f ON f.volume_id=j.value->>1 AND f.path=j.value->>2 WHERE f.id!=j.value->>0 AND f.missing=0)",[&values])?;
        conn.execute("UPDATE files SET original_path=CASE ?1 WHEN 'TRASH' THEN files.path WHEN 'RESTORE' THEN NULL ELSE original_path END,
            trashed_at=CASE ?1 WHEN 'TRASH' THEN ?2 WHEN 'RESTORE' THEN NULL ELSE trashed_at END,
            volume_id=j.value->>1,path=j.value->>2,file_name=CASE WHEN ?1='TRASH' THEN file_name ELSE j.value->>3 END,
            file_identity=j.value->>4,missing=0 FROM json_each(?3) j WHERE files.id=j.value->>0",
            params![match change { PathChange::Move=>"MOVE",PathChange::Trash=>"TRASH",PathChange::Restore=>"RESTORE" },now,values])?;
    }
    Ok(PathUpdate::Individual(rows))
}

impl Db {
    pub fn mark_file_paths_missing(
        &self,
        paths: &[String],
    ) -> crate::infrastructure::error::DomainResult<()> {
        self.audio_transaction(|tx, state| {
            let rows = catalog_at_paths(tx, paths)?;
            if rows.iter().any(|row| state.current_file_id.as_deref() == Some(row.id.as_str())) {
                state.select("")?;
            }
            tx.execute("UPDATE files SET missing=1 WHERE id IN (SELECT value FROM json_each(?))",
                [json_param(&rows.into_iter().map(|r|r.id).collect::<Vec<_>>())?])?;
            Ok(())
        })
    }

    pub fn update_index_visibility(
        &self,
        scope: &crate::features::files::index_scope::Scope,
        paths: Option<&[String]>,
    ) -> plain_libs::rusqlite::Result<()> {
        self.with_conn(|connection| {
            let read_row = |row: &plain_libs::rusqlite::Row<'_>| -> plain_libs::rusqlite::Result<_> {
                Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?, row.get::<_, bool>(2)?, row.get::<_, FileKind>(3)?))
            };
            let changes = if let Some(paths) = paths {
                if paths.is_empty() { return Ok(()); }
                let volumes = connection.prepare("SELECT id,path FROM volumes WHERE instr(path,'://')=0")?
                    .query_map([], |row| Ok((row.get::<_,String>(0)?,row.get::<_,String>(1)?)))?
                    .collect::<plain_libs::rusqlite::Result<Vec<_>>>()?;
                let mut roots = Vec::new();
                for path in paths {
                    let path = plain_libs::utils::file_path::index_text(path);
                    for (id, volume) in &volumes {
                        let root = volume.trim_end_matches('/');
                        if path == root || root.starts_with(&format!("{}/",path.trim_end_matches('/'))) {
                            roots.push((id,None));
                        } else if let Some(relative) = path.strip_prefix(&format!("{root}/")) {
                            roots.push((id,Some(relative.to_owned())));
                        }
                    }
                }
                let rows = "SELECT c.file_id,COALESCE(c.original_path,c.path),c.indexed,c.kind FROM json_each(?1) j
                    CROSS JOIN file_catalog c ON c.volume_id=j.value->>0";
                connection.prepare(&format!("{rows} WHERE j.value->>1 IS NULL
                    UNION {rows} WHERE c.relative_path=j.value->>1
                    UNION {rows} WHERE c.relative_path>=(j.value->>1)||'/' AND c.relative_path<(j.value->>1)||'0'"))?
                    .query_map([json_param(&roots)?],read_row)?.collect::<plain_libs::rusqlite::Result<Vec<_>>>()?
            } else {
                connection.prepare("SELECT file_id,COALESCE(original_path,path),indexed,kind FROM file_catalog WHERE instr(path,'://')=0")?
                    .query_map([],read_row)?.collect::<plain_libs::rusqlite::Result<Vec<_>>>()?
            };
            let changed: Vec<_> = changes.into_iter().filter_map(|(id,path,indexed,kind)| {
                (scope.contains_entry(Path::new(&path), kind == FileKind::Directory) != indexed).then_some(id)
            }).collect();
            if !changed.is_empty() {
                connection.execute("UPDATE files SET indexed=NOT indexed WHERE id IN (SELECT value FROM json_each(?))",
                    [crate::infrastructure::db::json_param(&changed)?])?;
            }
            Ok(())
        })
    }

    pub fn refresh_volume_availability(&self) -> plain_libs::rusqlite::Result<()> {
        self.with_conn(|conn| {
            let volumes = conn
                .prepare("SELECT id,identity,path FROM volumes WHERE bookmark IS NULL AND instr(path,'://')=0")?
                .query_map([], |row| {
                    Ok((
                        row.get::<_, String>(0)?,
                        Volume {
                            identity: row.get(1)?,
                            path: row.get::<_, String>(2)?.into(),
                        },
                    ))
                })?
                .collect::<plain_libs::rusqlite::Result<Vec<_>>>()?;
            let facts = current_roots(conn,&volumes.iter().map(|(id,v)|(id.as_str(),v)).collect::<Vec<_>>())?;
            conn.execute("UPDATE volumes SET is_available=j.value FROM json_each(?) j
                WHERE volumes.id=j.key AND is_available<>j.value",[json_param(&facts)?])?;
            Ok(())
        })
    }
    pub fn prepare_file_path_change(
        &self,
        id: &str,
        source: &str,
        destination: &str,
        change: PathChange,
    ) -> plain_libs::rusqlite::Result<()> {
        let identity = plain_libs::utils::file_identity::within_volume_entry_key(Path::new(source))
            .map_err(sql_error)?;
        let volume_identity = locate(source)?.volume.identity;
        if locate(destination)?.volume.identity != volume_identity {
            return Err(plain_libs::rusqlite::Error::InvalidQuery);
        }
        let pending = PendingPathChange {
            source: source.into(),
            destination: destination.into(),
            volume_identity,
            identity,
            change,
        };
        let value = plain_libs::serde_json::to_string(&pending).map_err(sql_error)?;
        self.with_conn(|conn| {
            conn.execute(
                "INSERT INTO key_values(key,value) VALUES(?1,?2)",
                params![format!("file_path_change:{id}"), value],
            )
            .map(|_| ())
        })
    }

    pub(crate) fn finish_file_path_change(
        &self,
        source: &str,
        destination: &str,
        change: PathChange,
        renamed: bool,
        pending: Option<&str>,
    ) -> plain_libs::rusqlite::Result<PathUpdate> {
        self.with_conn(|conn| {
            let tx = conn.unchecked_transaction()?;
            let update = change_paths(&tx, source, destination, change, renamed)?;
            if let Some(id) = pending {
                tx.execute("DELETE FROM key_values WHERE key=?1", [format!("file_path_change:{id}")])?;
            }
            tx.commit()?;
            Ok(update)
        })
    }
    pub fn register_volume(&self, path: &Path) -> plain_libs::rusqlite::Result<Option<String>> {
        let Some(location) = available_location(path)? else {
            return Ok(None);
        };
        self.with_conn(|conn| {
            let tx = conn.unchecked_transaction()?;
            let (id, _) = bind_volume(&tx, &location)?;
            tx.commit()?;
            Ok(Some(id))
        })
    }

    pub fn set_volume_index(
        &self,
        id: &str,
        mode: crate::infrastructure::db::FileIndexMode,
        included_dirs: &[String],
        excluded_dirs: &[String],
    ) -> plain_libs::rusqlite::Result<bool> {
        let included = plain_libs::serde_json::to_string(included_dirs).map_err(sql_error)?;
        let excluded = plain_libs::serde_json::to_string(excluded_dirs).map_err(sql_error)?;
        self.with_conn(|conn| {
            Ok(conn.execute(
                "UPDATE volumes SET index_mode=?1,included_dirs=?2,excluded_dirs=?3 WHERE id=?4",
                params![mode, included, excluded, id],
            )? != 0)
        })
    }

    pub(crate) fn volume_aliases(&self) -> plain_libs::rusqlite::Result<VolumeAliases> {
        self.with_conn(|conn| {
            let mut statement = conn.prepare("SELECT id,identity,alias,bookmark IS NOT NULL FROM volumes")?;
            let mut rows = statement.query([])?;
            let mut aliases = VolumeAliases::default();
            while let Some(row) = rows.next()? {
                if row.get::<_, bool>(3)? {
                    aliases.bookmarks.insert(row.get(0)?, row.get(2)?);
                } else {
                    aliases.filesystems.insert(row.get(1)?, row.get(2)?);
                }
            }
            Ok(aliases)
        })
    }

    pub fn set_volume_alias(
        &self,
        id: &str,
        alias: &str,
        bookmarked: bool,
    ) -> plain_libs::rusqlite::Result<bool> {
        self.with_conn(|conn| {
            Ok(conn.execute(
                "UPDATE volumes SET alias=?1 WHERE id=?2 AND (bookmark IS NOT NULL)=?3",
                params![alias.trim(), id, bookmarked],
            )? == 1)
        })
    }

    pub fn record_volume_scan(
        &self,
        id: &str,
        status: crate::infrastructure::db::FileIndexScanStatus,
        count: i64,
        total: Option<i64>,
    ) -> plain_libs::rusqlite::Result<()> {
        let at = super::db_time::now_iso();
        self.with_conn(|conn| {
            let changed = conn.execute(
                "UPDATE volumes SET last_scan_at=?1,last_scan_status=?2,last_scan_count=?3,last_scan_total=?4 WHERE id=?5",
                params![at, status, count, total, id],
            )?;
            if changed != 1 { return Err(plain_libs::rusqlite::Error::QueryReturnedNoRows); }
            Ok(())
        })
    }

    pub fn volumes(&self) -> plain_libs::rusqlite::Result<Vec<VolumeRow>> {
        self.with_conn(|conn| {
            conn.prepare("SELECT id,identity,path,is_available,index_mode,included_dirs,excluded_dirs,last_scan_at,last_scan_status,last_scan_count,last_scan_total,alias FROM volumes WHERE bookmark IS NULL ORDER BY path")?
                .query_map([], |row| {
                    let path: String = row.get(2)?;
                    let path = if path.contains("://") { path } else { crate::features::files::index_scope::normalized(Path::new(&path)) };
                    Ok(VolumeRow {
                        alias: row.get(11)?,
                        last_scan_at: row.get(7)?,
                        last_scan_status: row.get(8)?,
                        last_scan_count: row.get(9)?,
                        last_scan_total: row.get(10)?,
                        id: row.get(0)?,
                        identity: row.get(1)?,
                        path,
                        is_available: row.get(3)?,
                        index_mode: row.get(4)?,
                        included_dirs: plain_libs::serde_json::from_str(&row.get::<_, String>(5)?).map_err(sql_error)?,
                        excluded_dirs: plain_libs::serde_json::from_str(&row.get::<_, String>(6)?).map_err(sql_error)?,
                    })
                })?
                .collect()
        })
    }

    pub fn file(&self, id: &str) -> plain_libs::rusqlite::Result<Option<FileRow>> {
        self.with_conn(|conn| {
            conn.query_row(
                &format!("SELECT {COLUMNS} FROM files WHERE id=?1"),
                [id],
                from_row,
            )
            .optional()
        })
    }

    pub fn record_file_paths(
        &self,
        paths: &[String],
        file_kind: Option<FileKind>,
    ) -> plain_libs::rusqlite::Result<Vec<FileRow>> {
        self.record_file_path_inputs(
            paths.iter().map(|path| (path.as_str(), file_kind)),
            None,
            |conn, ids| conn.prepare(&format!("SELECT {} FROM json_each(?) j CROSS JOIN files f ON f.id=j.value ORDER BY j.key",COLUMNS.split(',').map(|c|format!("f.{c}")).collect::<Vec<_>>().join(",")))?
                .query_map([json_param(ids)?],from_row)?.collect(),
        )
    }

    pub(crate) fn record_scan_paths(
        &self,
        paths: &[(String, FileKind)],
        scan_id: &str,
    ) -> plain_libs::rusqlite::Result<Vec<ScannedPath>> {
        let mut batch = ScanBatch { id: scan_id, records: Vec::with_capacity(paths.len()) };
        self.record_file_path_inputs(
            paths.iter().map(|(path, kind)| (path.as_str(), Some(*kind))),
            Some(&mut batch),
            |_, _| Ok(()),
        )?;
        Ok(batch.records)
    }

    fn record_file_path_inputs<'a, T>(
        &self,
        paths: impl Iterator<Item = (&'a str, Option<FileKind>)>,
        scan: Option<&mut ScanBatch<'_>>,
        read: impl Fn(&Connection, &[String]) -> plain_libs::rusqlite::Result<T>,
    ) -> plain_libs::rusqlite::Result<T> {
        let facts = paths
            .filter_map(|(path, kind)| match file_input(path, kind) {
                Err(_) if scan.is_some() && std::fs::symlink_metadata(path)
                    .is_err_and(|err| err.kind() == std::io::ErrorKind::NotFound) => None,
                result => Some(result),
            })
            .collect::<plain_libs::rusqlite::Result<Vec<_>>>()?;
        self.with_conn(|conn| {
            let tx = conn.unchecked_transaction()?;
            let ids = upsert(&tx,&facts,scan)?;
            let rows = read(&tx,&ids)?;
            tx.commit()?;
            Ok(rows)
        })
    }
}

#[cfg(test)]
#[path = "../../../../../tests/plain-rs/unit/infrastructure/db/repositories/files.rs"]
mod tests;

pub(crate) fn media_order_sql(sort: crate::features::prefs::settings::MediaSortBy) -> &'static str {
    use crate::features::prefs::settings::MediaSortBy;
    match sort {
        MediaSortBy::UpdatedAtAsc => "updated_at ASC,file_id",
        MediaSortBy::UpdatedAtDesc => "updated_at DESC,file_id",
        MediaSortBy::SizeAsc => "size_bytes ASC,file_id",
        MediaSortBy::SizeDesc => "size_bytes DESC,file_id",
        MediaSortBy::TitleAsc => "title COLLATE NOCASE ASC,file_id",
        MediaSortBy::NameAsc => "file_name COLLATE NOCASE ASC,file_id",
        MediaSortBy::TitleDesc => "title COLLATE NOCASE DESC,file_id",
        MediaSortBy::NameDesc => "file_name COLLATE NOCASE DESC,file_id",
        MediaSortBy::TakenAtDesc => "capture_at DESC,updated_at DESC,file_id",
    }
}
