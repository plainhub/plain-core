use crate::features::enums::DataType;
use crate::infrastructure::db::Db;
use crate::infrastructure::db::MediaFileMetadata;
use crate::infrastructure::db::MediaFileMetadataAvailability;
use crate::infrastructure::db::MediaFileMetadataRead;
use crate::infrastructure::db::MediaFileRow;
use plain_libs::rusqlite::{OptionalExtension, params};

pub const COLUMNS: &str = "id,data_type,path,title,artist,bucket_id,size_bytes,duration_ms,width,height,rotation,taken_at,created_at,updated_at,favorited,trashed,original_path,album,album_artist,thumb_hash";

pub fn from_row(row: &plain_libs::rusqlite::Row<'_>) -> plain_libs::rusqlite::Result<MediaFileRow> {
    Ok(MediaFileRow {
        id: row.get(0)?,
        data_type: row.get(1)?,
        path: row.get(2)?,
        title: row.get(3)?,
        artist: row.get(4)?,
        bucket_id: row.get(5)?,
        size_bytes: row.get(6)?,
        duration_ms: row.get(7)?,
        width: row.get(8)?,
        height: row.get(9)?,
        rotation: row.get(10)?,
        taken_at: row.get(11)?,
        created_at: row.get(12)?,
        updated_at: row.get(13)?,
        favorited: row.get(14)?,
        trashed: row.get(15)?,
        original_path: row.get(16)?,
        album: row.get(17)?,
        album_artist: row.get(18)?,
        thumb_hash: row.get(19)?,
    })
}

pub const SOURCE: &str = "file_catalog";

pub(crate) fn init(conn: &plain_libs::rusqlite::Connection) -> plain_libs::rusqlite::Result<()> {
    conn.execute_batch("CREATE TEMP VIEW file_catalog AS SELECT f.id AS id,f.id AS file_id,
CASE f.kind WHEN 'AUDIO' THEN 1 WHEN 'VIDEO' THEN 2 WHEN 'IMAGE' THEN 3 WHEN 'DOC' THEN 24 ELSE 22 END AS data_type,
CASE WHEN substr(v.path,-1)='/' THEN v.path||f.path ELSE v.path||CASE WHEN f.path='' THEN '' ELSE '/'||f.path END END AS path,
f.file_name,f.kind,f.volume_id,f.path AS relative_path,f.file_identity,f.missing,f.indexed,v.is_available,
CASE WHEN f.kind='DOC' THEN f.file_name ELSE COALESCE(f.title,'') END AS title,COALESCE(f.artist,'') AS artist,COALESCE(f.album,'') AS album,COALESCE(f.album_artist,'') AS album_artist,
CASE WHEN instr(v.path,'://')>0 THEN v.path||v.identity ELSE CASE WHEN instr(f.path,'/')=0 THEN CASE WHEN v.path='/' THEN '/' ELSE rtrim(v.path,'/') END ELSE rtrim(v.path,'/')||'/'||substr(f.path,1,length(f.path)-length(f.file_name)-1) END END AS bucket_id,
COALESCE(f.mime_type,'') AS mime_type,CAST(COALESCE(f.size_bytes,0) AS INTEGER) AS size_bytes,CAST(COALESCE(f.duration_ms,0) AS INTEGER) AS duration_ms,
CAST(COALESCE(f.width,0) AS INTEGER) AS width,CAST(COALESCE(f.height,0) AS INTEGER) AS height,CAST(COALESCE(f.rotation,0) AS INTEGER) AS rotation,f.taken_at,COALESCE(f.created_at,f.updated_at) AS created_at,f.updated_at,
COALESCE(f.taken_at,f.created_at,f.updated_at) AS capture_at,
f.thumb_hash,f.favorited,f.trashed_at,f.trashed_at IS NOT NULL AS trashed,
CASE WHEN f.original_path IS NULL THEN NULL ELSE rtrim(v.path,'/')||'/'||f.original_path END AS original_path
FROM files f JOIN volumes v ON v.id=f.volume_id")
}

fn kind(data_type: DataType) -> plain_libs::rusqlite::Result<crate::infrastructure::db::FileKind> {
    crate::infrastructure::db::FileKind::try_from(data_type).map_err(super::files::sql_error)
}

impl Db {
    pub fn record_media_files(
        &self,
        files: &[MediaFileMetadata],
    ) -> plain_libs::rusqlite::Result<Vec<MediaFileRow>> {
        self.record_media_file_inputs(
            files
                .iter()
                .map(|file| (file, MediaFileMetadataAvailability::ALL, None)),
            None,
        )
    }

    pub fn record_media_file_reads(
        &self,
        files: &[MediaFileMetadataRead],
    ) -> plain_libs::rusqlite::Result<Vec<MediaFileRow>> {
        self.record_scanned_media(files, None)
    }

    pub(crate) fn record_scanned_media(
        &self,
        files: &[MediaFileMetadataRead],
        scan_id: Option<&str>,
    ) -> plain_libs::rusqlite::Result<Vec<MediaFileRow>> {
        self.record_media_file_inputs(files.iter().map(|file| {
            (
                &file.metadata,
                file.available,
                file.file_identity.as_deref(),
            )
        }), scan_id)
    }

    fn record_media_file_inputs<'a>(
        &self,
        files: impl IntoIterator<
            Item = (
                &'a MediaFileMetadata,
                MediaFileMetadataAvailability,
                Option<&'a str>,
            ),
        >,
        scan_id: Option<&str>,
    ) -> plain_libs::rusqlite::Result<Vec<MediaFileRow>> {
        use crate::infrastructure::db::json_param;
        use plain_libs::utils::dbtime::normalize;
        let mut inputs = Vec::new();
        let mut metadata = Vec::new();
        for (file,a,identity) in files {
            inputs.push(super::files::FileInput{ location:super::files::locate(&file.path)?,kind:Some(kind(file.data_type)?),
                identity:identity.map(str::to_owned),size:Some(file.size_bytes),created:Some(normalize(&file.created_at)?),updated:normalize(&file.updated_at)? });
            metadata.push((a.tags,&file.title,&file.artist,&file.album,&file.album_artist,a.duration,file.duration_ms,a.dimensions,
                file.width,file.height,a.rotation,file.rotation,a.taken_at,file.taken_at.as_deref().map(normalize).transpose()?));
        }
        self.with_conn(|conn| {
            let tx=conn.unchecked_transaction()?;
            // Only enrich the file version already indexed by the directory walk.
            if scan_id.is_some() {
                let mut volumes = super::files::VolumeBindings::default();
                let mut keys = Vec::with_capacity(inputs.len());
                for input in &inputs {
                    let (volume, path) = volumes.bind(&tx, &input.location)?;
                    keys.push((volume, path, &input.identity, input.size, &input.updated));
                }
                let mut stmt = tx.prepare_cached(
                    "SELECT j.key FROM json_each(?) j CROSS JOIN files f
                     ON f.volume_id=j.value->>0 AND f.path=j.value->>1 AND f.missing=0
                     AND f.file_identity IS j.value->>2 AND f.size_bytes=j.value->>3
                     AND f.updated_at=j.value->>4"
                )?;
                let current = stmt.query_map([json_param(&keys)?], |row| row.get::<_, i64>(0).map(|index| index as usize))?
                    .collect::<plain_libs::rusqlite::Result<std::collections::HashSet<_>>>()?;
                (inputs, metadata) = inputs.into_iter().zip(metadata).enumerate()
                    .filter_map(|(index, item)| current.contains(&index).then_some(item))
                    .unzip();
            }
            let ids = super::files::upsert(&tx, &inputs, None)?;
            let rows = ids.iter().zip(metadata).collect::<Vec<_>>();
            tx.execute("UPDATE files SET last_seen_scan_id=coalesce(?2,last_seen_scan_id),title=CASE WHEN j.value->1->>0 THEN j.value->1->>1 ELSE title END,
                artist=CASE WHEN j.value->1->>0 THEN j.value->1->>2 ELSE artist END,album=CASE WHEN j.value->1->>0 THEN j.value->1->>3 ELSE album END,
                album_artist=CASE WHEN j.value->1->>0 THEN j.value->1->>4 ELSE album_artist END,duration_ms=CASE WHEN j.value->1->>5 THEN j.value->1->>6 ELSE duration_ms END,
                width=CASE WHEN j.value->1->>7 THEN j.value->1->>8 ELSE width END,height=CASE WHEN j.value->1->>7 THEN j.value->1->>9 ELSE height END,
                rotation=CASE WHEN j.value->1->>10 THEN j.value->1->>11 ELSE rotation END,taken_at=CASE WHEN j.value->1->>12 THEN j.value->1->>13 ELSE taken_at END
                FROM json_each(?1) j WHERE files.id=j.value->>0",plain_libs::rusqlite::params![json_param(&rows)?, scan_id])?;
            let fields = COLUMNS.split(',').map(|c|format!("f.{c}")).collect::<Vec<_>>().join(",");
            let rows = tx.prepare(&format!("SELECT {fields} FROM json_each(?) j CROSS JOIN {SOURCE} f ON f.id=j.value ORDER BY j.key"))?
                .query_map([json_param(&ids)?],from_row)?.collect::<plain_libs::rusqlite::Result<Vec<_>>>()?;
            tx.commit()?;
            Ok(rows)
        })
    }

    pub fn media_file_by_path(
        &self,
        data_type: DataType,
        path: &str,
    ) -> plain_libs::rusqlite::Result<Option<MediaFileRow>> {
        kind(data_type)?;
        let location = super::files::locate(path)?;
        self.with_conn(|conn| {
            let volume:Option<(String,String)>=conn.query_row("SELECT id,path FROM volumes WHERE identity=?1",[&location.volume.identity],|row|Ok((row.get(0)?,row.get(1)?))).optional()?;
            let Some((volume_id,root))=volume else { return Ok(None); };
            let relative=location.path.strip_prefix(std::path::Path::new(&root)).or_else(|_|location.path.strip_prefix(&location.volume.path)).map_err(super::files::sql_error)?;
            let relative=super::files::relative_path(relative)?;
            conn.query_row(&format!("SELECT {COLUMNS} FROM {SOURCE} WHERE data_type=?1 AND missing=0 AND is_available=1 AND file_id IN (SELECT id FROM files WHERE volume_id=?2 AND path=?3 AND missing=0)"),params![data_type.kind(),volume_id,relative],from_row).optional()
        })
    }

    pub fn forget_media_file(&self, path: &str) -> plain_libs::rusqlite::Result<usize> {
        self.forget_media_file_types(path).map(|types| types.len())
    }
    pub fn forget_media_file_types(&self, path: &str) -> plain_libs::rusqlite::Result<Vec<i32>> {
        self.forget_media_files(&[path.to_owned()],false)
    }
    pub fn forget_media_path_types(&self, path: &str) -> plain_libs::rusqlite::Result<Vec<i32>> {
        self.forget_media_files(&[path.to_owned()],true)
    }

    pub(crate) fn forget_media_files(&self, paths:&[String], recursive:bool) -> plain_libs::rusqlite::Result<Vec<i32>> {
        let paths = paths.iter().filter(|p|!p.is_empty()).map(|path| {
            super::files::locate(path)?.path.into_os_string().into_string().map_err(|_|plain_libs::rusqlite::Error::InvalidQuery)
        }).collect::<plain_libs::rusqlite::Result<Vec<_>>>()?;
        if paths.is_empty() { return Ok(Vec::new()); }
        self.audio_transaction(|tx, state| {
            let rows = if recursive { super::files::catalog_under_path(tx,&paths[0])? }
                else { super::files::catalog_at_paths(tx,&paths)? };
            let (ids,types):(Vec<_>,Vec<_>)=rows.into_iter().filter(|r|!r.missing).map(|r|(r.id,r.data_type)).unzip();
            if state.current_file_id.as_ref().is_some_and(|id|ids.contains(id)) { state.select("")?; }
            tx.execute("UPDATE files SET missing=1 WHERE id IN (SELECT value FROM json_each(?))",[crate::infrastructure::db::json_param(&ids)?])?;
            Ok(types)
        }).map_err(|error|match error {
            crate::infrastructure::error::DomainError::Sqlite(error)=>error,
            error=>super::files::sql_error(error),
        })
    }

    pub fn media_file_list(
        &self,
        data_type: DataType,
        limit: u32,
        offset: u32,
    ) -> plain_libs::rusqlite::Result<Vec<MediaFileRow>> {
        let kind = kind(data_type)?;
        let directories = if data_type == DataType::File {
            " OR kind='DIRECTORY'"
        } else {
            ""
        };
        self.with_conn(|conn| conn.prepare(&format!("SELECT {COLUMNS} FROM {SOURCE} WHERE (kind=?1{directories}) AND trashed_at IS NULL AND missing=0 AND indexed=1 AND is_available=1 ORDER BY updated_at DESC,file_id LIMIT ?2 OFFSET ?3"))?
            .query_map(params![kind,limit,offset],from_row)?.collect())
    }
    pub fn media_file_count(&self, data_type: DataType) -> plain_libs::rusqlite::Result<i64> {
        let kind = kind(data_type)?;
        let directories = if data_type == DataType::File {
            " OR kind='DIRECTORY'"
        } else {
            ""
        };
        self.with_conn(|conn|conn.query_row(&format!("SELECT count(*) FROM {SOURCE} WHERE (kind=?1{directories}) AND trashed_at IS NULL AND missing=0 AND indexed=1 AND is_available=1"),[kind],|row|row.get(0)))
    }
}

#[cfg(test)]
#[path = "../../../../../tests/plain-rs/unit/infrastructure/db/repositories/media_file.rs"]
mod tests;
