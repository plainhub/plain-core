use plain_libs::rusqlite::Connection;

pub(crate) fn init(conn: &Connection) -> plain_libs::rusqlite::Result<()> {
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS chats (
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
);",
    )
}
