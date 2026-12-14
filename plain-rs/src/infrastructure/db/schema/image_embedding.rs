use plain_libs::rusqlite::Connection;

pub(crate) fn init(conn: &Connection) -> plain_libs::rusqlite::Result<()> {
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS image_embeddings (
    file_id TEXT NOT NULL PRIMARY KEY CHECK(length(file_id)>0),
    path TEXT NOT NULL,
    embedding BLOB NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_image_embeddings_path ON image_embeddings(path);",
    )
}
