use plain_libs::rusqlite::Connection;

pub(crate) fn init(connection: &Connection) -> plain_libs::rusqlite::Result<()> {
    connection.execute_batch(
        "CREATE TABLE IF NOT EXISTS volumes (
    id TEXT PRIMARY KEY NOT NULL CHECK(length(id)>0),
    identity TEXT NOT NULL UNIQUE CHECK(length(identity)>0),
    path TEXT NOT NULL CHECK(length(path)>0),
    alias TEXT NOT NULL DEFAULT '',
    is_available INTEGER NOT NULL CHECK(is_available IN (0,1)),
    index_mode TEXT NOT NULL DEFAULT 'UNCONFIGURED' CHECK(index_mode IN ('UNCONFIGURED','DISABLED','ALLOWLIST','BLOCKLIST')),
    included_dirs TEXT NOT NULL DEFAULT '[]',
    excluded_dirs TEXT NOT NULL DEFAULT '[]',
    last_scan_at TEXT,
    last_scan_status TEXT CHECK(last_scan_status IN ('COMPLETED','CANCELED','FAILED')),
    last_scan_count INTEGER CHECK(last_scan_count>=0),
    last_scan_total INTEGER CHECK(last_scan_total>=0),
    bookmark BLOB
) STRICT;

CREATE TABLE IF NOT EXISTS files (
    id TEXT PRIMARY KEY NOT NULL CHECK(length(id)>0),
    volume_id TEXT NOT NULL REFERENCES volumes(id) ON DELETE RESTRICT,
    path TEXT NOT NULL,
    file_name TEXT NOT NULL,
    kind TEXT NOT NULL CHECK(kind IN ('FILE','DIRECTORY','IMAGE','VIDEO','AUDIO','DOC')),
    file_identity TEXT,
    mime_type TEXT,
    size_bytes INTEGER CHECK(size_bytes>=0),
    created_at TEXT,
    updated_at TEXT NOT NULL,
    missing INTEGER NOT NULL DEFAULT 0 CHECK(missing IN (0,1)),
    last_seen_scan_id TEXT,
    indexed INTEGER NOT NULL DEFAULT 1 CHECK(indexed IN (0,1)),
    favorited INTEGER NOT NULL DEFAULT 0 CHECK(favorited IN (0,1)),
    trashed_at TEXT,
    original_path TEXT,
    duration_ms INTEGER CHECK(duration_ms>=0),
    width INTEGER CHECK(width>=0),
    height INTEGER CHECK(height>=0),
    rotation INTEGER CHECK(rotation IN (0,90,180,270)),
    taken_at TEXT,
    thumb_hash BLOB CHECK(length(thumb_hash) BETWEEN 5 AND 25),
    title TEXT,
    artist TEXT,
    album TEXT,
    album_artist TEXT,
    CHECK(path<>'' OR kind='DIRECTORY'),
    CHECK(substr(path,1,1)<>'/'),
    CHECK(instr(path,char(92))=0 AND instr(path,char(0))=0),
    CHECK(instr('/'||path||'/','/../')=0 AND instr('/'||path||'/','/./')=0),
    CHECK(instr(path,'//')=0 AND (path='' OR substr(path,-1)<>'/')),
    CHECK((trashed_at IS NULL)=(original_path IS NULL)),
    CHECK(original_path IS NULL OR (
        substr(original_path,1,1)<>'/' AND instr(original_path,char(92))=0
        AND instr(original_path,char(0))=0
        AND instr('/'||original_path||'/','/../')=0
        AND instr('/'||original_path||'/','/./')=0
        AND instr(original_path,'//')=0
        AND (original_path='' OR substr(original_path,-1)<>'/')
    ))
) STRICT;
CREATE UNIQUE INDEX IF NOT EXISTS uidx_files_volume_id_path ON files(volume_id,path)
    WHERE missing=0;
CREATE INDEX IF NOT EXISTS idx_files_volume_id_path ON files(volume_id,path);
CREATE INDEX IF NOT EXISTS idx_files_volume_id_file_identity ON files(volume_id,file_identity)
    WHERE file_identity IS NOT NULL;
CREATE INDEX IF NOT EXISTS idx_files_kind_updated_at_id ON files(kind,updated_at,id)
    WHERE missing=0 AND trashed_at IS NULL;
CREATE INDEX IF NOT EXISTS idx_files_kind_id ON files(kind,id) WHERE missing=0 AND trashed_at IS NULL;
CREATE INDEX IF NOT EXISTS idx_files_kind_indexed_updated_at_id ON files(kind,indexed,updated_at DESC,id,volume_id,path,file_name,size_bytes,missing,trashed_at)
    WHERE missing=0 AND trashed_at IS NULL;
CREATE INDEX IF NOT EXISTS idx_files_kind_indexed_capture_at_updated_at_id
    ON files(kind,indexed,COALESCE(taken_at,created_at,updated_at) DESC,updated_at DESC,id)
    WHERE kind='VIDEO' AND indexed=1 AND missing=0 AND trashed_at IS NULL;
CREATE INDEX IF NOT EXISTS idx_files_thumb_hash_pending ON files(kind,updated_at DESC,id DESC)
    WHERE thumb_hash IS NULL AND kind IN ('IMAGE','VIDEO') AND indexed=1 AND missing=0 AND trashed_at IS NULL;
CREATE INDEX IF NOT EXISTS idx_files_trashed_media_kind_volume ON files(kind,volume_id)
    WHERE trashed_at IS NOT NULL AND missing=0 AND indexed=1
      AND (kind='AUDIO' OR kind='VIDEO' OR kind='IMAGE' OR kind='DOC');
CREATE INDEX IF NOT EXISTS idx_files_trashed_at_id ON files(trashed_at,id) WHERE trashed_at IS NOT NULL;
CREATE INDEX IF NOT EXISTS idx_files_volume_id_path_missing_trashed ON files(volume_id,path,missing)
    WHERE trashed_at IS NOT NULL;

CREATE VIRTUAL TABLE IF NOT EXISTS file_names_fts USING fts5(
    file_name, content='files', content_rowid='rowid', tokenize='trigram'
);
CREATE TRIGGER IF NOT EXISTS files_after_insert AFTER INSERT ON files BEGIN
    INSERT INTO file_names_fts(rowid,file_name) VALUES(new.rowid,new.file_name);
END;
CREATE TRIGGER IF NOT EXISTS files_after_delete AFTER DELETE ON files BEGIN
    INSERT INTO file_names_fts(file_names_fts,rowid,file_name) VALUES('delete',old.rowid,old.file_name);
END;
CREATE TRIGGER IF NOT EXISTS files_after_file_name_update AFTER UPDATE OF file_name ON files
WHEN old.file_name IS NOT new.file_name BEGIN
    INSERT INTO file_names_fts(file_names_fts,rowid,file_name) VALUES('delete',old.rowid,old.file_name);
    INSERT INTO file_names_fts(rowid,file_name) VALUES(new.rowid,new.file_name);
END;",
    )
}
