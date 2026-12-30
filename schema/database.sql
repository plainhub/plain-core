-- plain-core SQLite DDL (SQLite, WAL mode)
-- Generated; do not edit manually. Source: plain-rs/src/infrastructure/db/schema/*.rs and plain-libs/src/kv/schema.rs
-- Generate: node scripts/gen-db-schema-sql.mjs --write
-- Check: node scripts/gen-db-schema-sql.mjs

PRAGMA user_version = 2;

CREATE TABLE IF NOT EXISTS app_files (
    id TEXT NOT NULL PRIMARY KEY CHECK(length(id)>0),
    size_bytes INTEGER NOT NULL CHECK(size_bytes>=0),
    mime_type TEXT NOT NULL,
    real_path TEXT NOT NULL,
    ref_count INTEGER NOT NULL CHECK(ref_count>=0),
    weak_hash TEXT NOT NULL,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_app_files_size_bytes_weak_hash ON app_files(size_bytes, weak_hash);

CREATE TABLE IF NOT EXISTS archived_sms_conversations (
    conversation_id TEXT NOT NULL PRIMARY KEY CHECK(length(conversation_id)>0),
    archived_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS audio_queue_items (
    file_id TEXT NOT NULL PRIMARY KEY CHECK(length(file_id)>0),
    sort_order INTEGER NOT NULL CHECK(sort_order>=0)
);

CREATE INDEX IF NOT EXISTS idx_audio_queue_items_sort_order ON audio_queue_items(sort_order);

CREATE TABLE IF NOT EXISTS audio_playlists (
    id TEXT NOT NULL PRIMARY KEY CHECK(length(id)>0),
    name TEXT NOT NULL,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS audio_playlist_items (
    id TEXT NOT NULL PRIMARY KEY CHECK(length(id)>0),
    playlist_id TEXT NOT NULL,
    file_id TEXT NOT NULL,
    sort_order INTEGER NOT NULL CHECK(sort_order>=0),
    added_at TEXT NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_audio_playlist_items_file_id ON audio_playlist_items(file_id);

CREATE UNIQUE INDEX IF NOT EXISTS uidx_audio_playlist_items_playlist_id_file_id ON audio_playlist_items(playlist_id, file_id);

CREATE INDEX IF NOT EXISTS idx_audio_playlist_items_playlist_id_sort_order ON audio_playlist_items(playlist_id, sort_order);

CREATE TABLE IF NOT EXISTS events (
    id TEXT NOT NULL PRIMARY KEY CHECK(length(id)>0),
    type TEXT NOT NULL,
    data TEXT NOT NULL CHECK(json_valid(data)),
    client_id TEXT,
    client_name TEXT,
    client_ip TEXT,
    os_name TEXT,
    os_version TEXT,
    app_name TEXT,
    app_version TEXT,
    created_at TEXT NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_events_created_at_id ON events(created_at DESC,id DESC);

CREATE TABLE IF NOT EXISTS bookmarks (
    id TEXT NOT NULL CHECK(length(id)>0),
    url TEXT NOT NULL,
    title TEXT NOT NULL,
    favicon_path TEXT NOT NULL,
    group_id TEXT REFERENCES bookmark_groups(id),
    pinned INTEGER NOT NULL CHECK(pinned IN (0,1)),
    click_count INTEGER NOT NULL CHECK(click_count>=0),
    last_clicked_at TEXT,
    sort_order INTEGER NOT NULL CHECK(sort_order>=0),
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL,
    PRIMARY KEY(id)
);

CREATE INDEX IF NOT EXISTS idx_bookmarks_group_id ON bookmarks(group_id);

CREATE TABLE IF NOT EXISTS bookmark_groups (
    id TEXT NOT NULL CHECK(length(id)>0),
    name TEXT NOT NULL,
    collapsed INTEGER NOT NULL CHECK(collapsed IN (0,1)),
    sort_order INTEGER NOT NULL CHECK(sort_order>=0),
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL,
    PRIMARY KEY(id)
);

CREATE TABLE IF NOT EXISTS chats (
    id TEXT NOT NULL CHECK(length(id)>0),
    from_id TEXT NOT NULL,
    to_id TEXT NOT NULL,
    channel_id TEXT,
    status TEXT NOT NULL DEFAULT 'PENDING' CHECK(status IN ('PENDING','SENT','PARTIAL','FAILED')),
    status_data TEXT,
    content TEXT NOT NULL,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL,
    PRIMARY KEY(id)
);

CREATE INDEX IF NOT EXISTS idx_chats_from_id ON chats(from_id);

CREATE INDEX IF NOT EXISTS idx_chats_to_id ON chats(to_id);

CREATE INDEX IF NOT EXISTS idx_chats_channel_order ON chats(channel_id,julianday(created_at) DESC,id DESC);

CREATE TABLE IF NOT EXISTS chat_attachment_names (
    chat_id TEXT NOT NULL,
    position INTEGER NOT NULL,
    file_id TEXT NOT NULL,
    file_name TEXT NOT NULL,
    created_at TEXT NOT NULL,
    chat_row INTEGER NOT NULL,
    PRIMARY KEY(chat_id,position)
) WITHOUT ROWID;

CREATE INDEX IF NOT EXISTS idx_chat_attachment_names_file ON chat_attachment_names(file_id,created_at DESC,chat_row,position);

CREATE VIEW IF NOT EXISTS chat_attachment_items AS
    SELECT c.id AS chat_id, item.key AS position,
    substr(item.value->>'$.attachment.uri',5,instr(substr(item.value->>'$.attachment.uri',5)||'.','.')-1) AS file_id,
    item.value->>'$.attachment.fileName' AS file_name, c.created_at, c.rowid AS chat_row
    FROM chats c CROSS JOIN json_each(CASE WHEN json_valid(c.content) THEN c.content END,'$.value.items') item
    WHERE item.type='object' AND typeof(item.key)='integer'
    AND substr(item.value->>'$.attachment.uri',1,4)='fid:'
AND json_type(item.value,'$.attachment.fileName')='text' AND file_name<>'';

CREATE TRIGGER IF NOT EXISTS chats_insert_names AFTER INSERT ON chats BEGIN
    INSERT INTO chat_attachment_names SELECT * FROM chat_attachment_items WHERE chat_id=NEW.id;
END;

CREATE TRIGGER IF NOT EXISTS chats_update_names AFTER UPDATE OF content,created_at,id ON chats BEGIN
    DELETE FROM chat_attachment_names WHERE chat_id=OLD.id;
    INSERT INTO chat_attachment_names SELECT * FROM chat_attachment_items WHERE chat_id=NEW.id;
END;

CREATE TRIGGER IF NOT EXISTS chats_delete_names AFTER DELETE ON chats BEGIN
    DELETE FROM chat_attachment_names WHERE chat_id=OLD.id;
END;

CREATE TABLE IF NOT EXISTS chat_receipts (
    receipt_id TEXT NOT NULL PRIMARY KEY CHECK(length(receipt_id)>0),
    peer_id TEXT NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_chat_receipts_peer_id ON chat_receipts(peer_id);

CREATE TABLE IF NOT EXISTS chat_channels (
    id TEXT NOT NULL CHECK(length(id)>0),
    name TEXT NOT NULL,
    owner_id TEXT,
    members TEXT NOT NULL,
    version INTEGER NOT NULL CHECK(version>=0) DEFAULT 0,
    status TEXT NOT NULL DEFAULT 'JOINED' CHECK(status IN ('JOINED','LEFT','KICKED')),
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL,
    PRIMARY KEY(id)
);

CREATE TABLE IF NOT EXISTS clipboards (
    id TEXT NOT NULL PRIMARY KEY CHECK(length(id)>0),
    text TEXT NOT NULL,
    hash TEXT NOT NULL,
    source TEXT NOT NULL,
    label TEXT NOT NULL,
    sensitive INTEGER NOT NULL CHECK(sensitive IN (0,1)),
    created_at TEXT NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_clipboards_hash ON clipboards(hash);

CREATE TABLE IF NOT EXISTS favorite_folders (
    root_path     TEXT NOT NULL,
    relative_path TEXT NOT NULL,
    alias         TEXT,
    PRIMARY KEY (root_path, relative_path)
);

CREATE TABLE IF NOT EXISTS feeds (
    id TEXT NOT NULL PRIMARY KEY CHECK(length(id)>0),
    name TEXT NOT NULL,
    url TEXT NOT NULL,
    logo TEXT NOT NULL DEFAULT '',
    fetch_full_content INTEGER NOT NULL CHECK(fetch_full_content IN (0,1)),
    last_sync_at TEXT,
    last_error TEXT NOT NULL DEFAULT '{"code":"NONE","detail":""}',
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);

CREATE UNIQUE INDEX IF NOT EXISTS uidx_feeds_url ON feeds(url);

CREATE TABLE IF NOT EXISTS feed_entries (
    id TEXT NOT NULL PRIMARY KEY CHECK(length(id)>0),
    title TEXT NOT NULL,
    url TEXT NOT NULL,
    image TEXT NOT NULL,
    description TEXT NOT NULL,
    author TEXT NOT NULL,
    content TEXT NOT NULL,
    feed_id TEXT NOT NULL,
    source_entry_id TEXT NOT NULL,
    published_at TEXT NOT NULL,
    is_read INTEGER NOT NULL CHECK(is_read IN (0,1)),
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_feed_entries_feed_id_published_at_id ON feed_entries(feed_id,published_at DESC,id DESC);

CREATE UNIQUE INDEX IF NOT EXISTS uidx_feed_entries_feed_id_source_entry_id ON feed_entries(feed_id, source_entry_id);

CREATE TABLE IF NOT EXISTS volumes (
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
END;

CREATE TABLE IF NOT EXISTS image_editor_projects (
    id TEXT NOT NULL PRIMARY KEY CHECK(length(id)>0),
    state_b64 TEXT NOT NULL,
    thumbnail TEXT,
    canvas_width INTEGER NOT NULL CHECK(canvas_width>0),
    canvas_height INTEGER NOT NULL CHECK(canvas_height>0),
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_image_editor_projects_updated_at ON image_editor_projects(updated_at DESC);

CREATE TABLE IF NOT EXISTS image_embeddings (
    file_id TEXT NOT NULL PRIMARY KEY CHECK(length(file_id)>0),
    path TEXT NOT NULL,
    embedding BLOB NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_image_embeddings_path ON image_embeddings(path);

CREATE TABLE IF NOT EXISTS key_values (key TEXT PRIMARY KEY NOT NULL,value TEXT NOT NULL) STRICT, WITHOUT ROWID;

CREATE TABLE IF NOT EXISTS media_play_history (
    file_id TEXT NOT NULL PRIMARY KEY CHECK(length(file_id)>0),
    media_type TEXT NOT NULL CHECK(media_type IN ('AUDIO','VIDEO')),
    position_ms INTEGER NOT NULL CHECK(position_ms>=0),
    play_count INTEGER NOT NULL CHECK(play_count>=0),
    played_at TEXT NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_media_play_history_media_type_played_at ON media_play_history(media_type,played_at);

CREATE TABLE IF NOT EXISTS nearby_devices (
    id TEXT NOT NULL PRIMARY KEY CHECK(length(id)>0),
    name TEXT NOT NULL,
    ips TEXT NOT NULL,
    port INTEGER NOT NULL CHECK(port BETWEEN 1 AND 65535),
    remote_access INTEGER NOT NULL CHECK(remote_access IN (0, 1)),
    signature_public_key BLOB CHECK(signature_public_key IS NULL OR (typeof(signature_public_key)='blob' AND length(signature_public_key)=32)),
    device_type TEXT NOT NULL CHECK(device_type IN ('PHONE','TABLET','COMPUTER','TV','NAS','OTHER')),
    version TEXT NOT NULL,
    platform TEXT NOT NULL,
    last_seen_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS notes (
    id TEXT NOT NULL PRIMARY KEY CHECK(length(id)>0),
    title TEXT NOT NULL,
    content TEXT NOT NULL,
    deleted_at TEXT,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_notes_updated_at ON notes(updated_at DESC);

CREATE TABLE IF NOT EXISTS peers (
    id TEXT NOT NULL PRIMARY KEY CHECK(length(id)>0),
    name TEXT NOT NULL,
    ip TEXT NOT NULL,
    chat_token BLOB CHECK(chat_token IS NULL OR (typeof(chat_token)='blob' AND length(chat_token)=32)),
    signature_public_key BLOB CHECK(signature_public_key IS NULL OR (typeof(signature_public_key)='blob' AND length(signature_public_key)=32)),
    encryption_public_key BLOB CHECK(encryption_public_key IS NULL OR (typeof(encryption_public_key)='blob' AND length(encryption_public_key)=32)),
    status TEXT NOT NULL CHECK(status IN ('PAIRED','UNPAIRED','CHANNEL')),
    port INTEGER CHECK(port BETWEEN 1 AND 65535),
    device_type TEXT NOT NULL CHECK(device_type IN ('PHONE','TABLET','COMPUTER','TV','NAS','OTHER','UNKNOWN')),
    manage_token BLOB CHECK(manage_token IS NULL OR (typeof(manage_token)='blob' AND length(manage_token)=32)),
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS pomodoro_items (
    id TEXT NOT NULL PRIMARY KEY CHECK(length(id)>0),
    date TEXT NOT NULL UNIQUE,
    completed_count INTEGER NOT NULL CHECK(completed_count>=0),
    total_work_secs INTEGER NOT NULL CHECK(total_work_secs>=0),
    total_break_secs INTEGER NOT NULL CHECK(total_break_secs>=0),
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS scan_history (
    id TEXT PRIMARY KEY NOT NULL CHECK(length(id)>0),
    text TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS sessions (
    client_id TEXT NOT NULL PRIMARY KEY CHECK(length(client_id)>0),
    name TEXT NOT NULL DEFAULT '',
    type TEXT NOT NULL DEFAULT 'LOGIN' CHECK(type IN ('LOGIN','API_TOKEN')),
    client_ip TEXT NOT NULL,
    os_name TEXT NOT NULL,
    os_version TEXT NOT NULL,
    app_name TEXT NOT NULL,
    app_version TEXT NOT NULL,
    token BLOB NOT NULL CHECK(typeof(token)='blob' AND length(token)=32),
    url_token BLOB NOT NULL CHECK(typeof(url_token)='blob' AND length(url_token)=32),
    last_seen_at TEXT,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS shares (
    id TEXT NOT NULL PRIMARY KEY CHECK(length(id)>0),
    name TEXT NOT NULL,
    password TEXT NOT NULL,
    url_token BLOB CHECK(url_token IS NULL OR (typeof(url_token)='blob' AND length(url_token)=32)),
    expires_at TEXT,
    read_only INTEGER NOT NULL CHECK(read_only IN (0,1)),
    data TEXT NOT NULL,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS tags (
    id TEXT NOT NULL PRIMARY KEY CHECK(length(id)>0),
    name TEXT NOT NULL,
    type TEXT NOT NULL CHECK(type IN ('DEFAULT','AUDIO','VIDEO','IMAGE','SMS','CONTACT','NOTE','FEED_ENTRY','CALL','PACKAGE','FILE','APP_FILE','DOC')),
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS tag_relations (
    tag_id TEXT NOT NULL REFERENCES tags(id) ON DELETE CASCADE,
    target_key TEXT NOT NULL CHECK(length(target_key)>0),
    created_at TEXT NOT NULL,
    PRIMARY KEY (tag_id, target_key)
);

CREATE INDEX IF NOT EXISTS idx_tag_relations_target_key_tag_id ON tag_relations(target_key,tag_id);

CREATE TABLE IF NOT EXISTS trashed_sms (
    message_id TEXT NOT NULL CHECK(length(message_id)>0),
    is_mms INTEGER NOT NULL CHECK(is_mms IN (0,1)),
    trashed_at TEXT NOT NULL,
    PRIMARY KEY(message_id, is_mms)
);
