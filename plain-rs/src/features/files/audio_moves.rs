use crate::infrastructure::db::json_param;
use plain_libs::rusqlite::{Connection,Result};
use std::collections::BTreeMap;

pub(crate) fn apply(conn: &Connection, moves: &BTreeMap<&String,&String>) -> Result<()> {
    let ids = json_param(moves)?;
    let queue = conn.prepare("DELETE FROM audio_queue_items WHERE file_id IN (SELECT key FROM json_each(?)) RETURNING file_id,sort_order")?
        .query_map([&ids], |r|Ok((r.get::<_,String>(0)?,r.get::<_,i64>(1)?)))?.collect::<Result<Vec<_>>>()?;
    let items = conn.prepare("DELETE FROM audio_playlist_items WHERE file_id IN (SELECT key FROM json_each(?))
        RETURNING id,playlist_id,file_id,sort_order,added_at")?
        .query_map([ids], |r|Ok((r.get::<_,String>(0)?,r.get::<_,String>(1)?,r.get::<_,String>(2)?,r.get::<_,i64>(3)?,r.get::<_,String>(4)?)))?
        .collect::<Result<Vec<_>>>()?;
    if !queue.is_empty() {
        let queue = queue.into_iter().map(|(id,order)|(moves[&id],order)).collect::<Vec<_>>();
        conn.execute("INSERT INTO audio_queue_items(file_id,sort_order) SELECT value->>0,value->>1 FROM json_each(?) WHERE true
            ON CONFLICT(file_id) DO UPDATE SET sort_order=excluded.sort_order",[json_param(&queue)?])?;
    }
    if !items.is_empty() {
        let items = items.into_iter().map(|(id,playlist,file,order,added)|(id,playlist,moves[&file],order,added)).collect::<Vec<_>>();
        conn.execute("INSERT INTO audio_playlist_items(id,playlist_id,file_id,sort_order,added_at)
            SELECT value->>0,value->>1,value->>2,value->>3,value->>4 FROM json_each(?) WHERE true
            ON CONFLICT(playlist_id,file_id) DO UPDATE SET sort_order=min(audio_playlist_items.sort_order,excluded.sort_order),added_at=min(audio_playlist_items.added_at,excluded.added_at)",[json_param(&items)?])?;
    }
    Ok(())
}
