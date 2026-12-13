use crate::infrastructure::db::json_param;
use crate::features::enums::DataType;
use crate::features::media::audio::queue as audio_queue;
use crate::infrastructure::db::Db;
use crate::infrastructure::error::DomainError;
use crate::infrastructure::error::DomainResult;
use plain_libs::rusqlite::params;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Binding {
    pub media_type: i32,
    pub source_id: String,
    pub destination_id: String,
    pub source_path: String,
    pub destination_path: String,
}
fn kind(value: i32) -> DomainResult<DataType> {
    match value {
        1 => Ok(DataType::Audio),
        2 => Ok(DataType::Video),
        3 => Ok(DataType::Image),
        24 => Ok(DataType::Doc),
        22 => Ok(DataType::File),
        _ => Err(invalid("unsupported media move type")),
    }
}
pub fn rebind(
    db: &Db,
    bindings: &[Binding],
    source_root: &str,
    destination_root: &str,
) -> DomainResult<usize> {
    rebind_with_aliases(db, bindings, source_root, destination_root, &[])
}
pub fn rebind_with_aliases(
    db: &Db,
    bindings: &[Binding],
    source_root: &str,
    destination_root: &str,
    aliases: &[(String, String)],
) -> DomainResult<usize> {
    let mut sources = HashSet::new();
    let mut destinations = HashSet::new();
    for binding in bindings {
        kind(binding.media_type)?;
        if binding.source_id.is_empty()
            || binding.destination_id.is_empty()
            || binding.source_path.is_empty()
            || binding.destination_path.is_empty()
            || !sources.insert((binding.media_type, binding.source_id.as_str()))
            || !destinations.insert((binding.media_type, binding.destination_id.as_str()))
        {
            return Err(invalid("invalid media move binding"));
        }
    }
    if source_root.is_empty() || destination_root.is_empty() {
        return Err(invalid("file move roots required"));
    }
    db.audio_transaction(|tx, state| {
        let current_path = state.playback.path.clone();
        let changes: Vec<_> = bindings.iter().filter(|b|b.source_id!=b.destination_id)
            .map(|b| Ok((&b.source_id,&b.destination_id,kind(b.media_type)?))).collect::<DomainResult<_>>()?;
        let moves = json_param(&changes)?;
        let tags = tx.prepare("SELECT r.tag_id,j.value->>1,r.created_at FROM json_each(?) j
            JOIN tag_relations r ON r.target_key=j.value->>0 JOIN tags t ON t.id=r.tag_id AND t.type=j.value->>2")?
            .query_map([&moves],|r|Ok((r.get::<_,String>(0)?,r.get::<_,String>(1)?,r.get::<_,String>(2)?)))?
            .collect::<plain_libs::rusqlite::Result<Vec<_>>>()?;
        if !tags.is_empty() {
            tx.execute("DELETE FROM tag_relations WHERE (target_key,tag_id) IN
                (SELECT r.target_key,r.tag_id FROM json_each(?) j JOIN tag_relations r ON r.target_key=j.value->>0 JOIN tags t ON t.id=r.tag_id AND t.type=j.value->>2)",[&moves])?;
            insert_tags(tx,&json_param(&tags)?)?;
        }
        let history = tx.prepare("SELECT j.value->>1,h.position_ms,h.played_at,h.play_count,h.media_type
            FROM json_each(?) j JOIN media_play_history h ON h.file_id=j.value->>0 AND h.media_type=j.value->>2")?
            .query_map([&moves],|r|Ok((r.get::<_,String>(0)?,r.get::<_,i64>(1)?,r.get::<_,String>(2)?,r.get::<_,i64>(3)?,r.get::<_,String>(4)?)))?
            .collect::<plain_libs::rusqlite::Result<Vec<_>>>()?;
        tx.execute("DELETE FROM media_play_history WHERE (file_id,media_type) IN
            (SELECT value->>0,value->>2 FROM json_each(?1) UNION ALL SELECT value->>1,value->>2 FROM json_each(?1))",[&moves])?;
        if !history.is_empty() {
            tx.execute("INSERT INTO media_play_history(file_id,position_ms,played_at,play_count,media_type)
                SELECT value->>0,value->>1,value->>2,value->>3,value->>4 FROM json_each(?)",[json_param(&history)?])?;
        }
        let images: Vec<_> = bindings.iter().filter(|b|b.media_type==DataType::Image.kind())
            .flat_map(|b|[&b.source_id,&b.destination_id]).collect();
        if !images.is_empty() {
            tx.execute("DELETE FROM image_embeddings WHERE file_id IN (SELECT value FROM json_each(?))",[json_param(&images)?])?;
        }
        let audio: std::collections::BTreeMap<_,_> = changes.iter().filter(|(_,_,k)|*k==DataType::Audio).map(|(a,b,_)|(*a,*b)).collect();
        if !audio.is_empty() {
            super::audio_moves::apply(tx,&audio)?;
            if let Some(id) = state.current_file_id.as_ref().and_then(|id|audio.get(id)) {
                state.current_file_id = Some((*id).clone());
            }
        }
        if let Some(binding) = bindings.iter().find(|b| b.media_type==DataType::Audio.kind() && current_path==b.source_path) {
            state.select(&binding.destination_path)?;
        }
        let retained = bindings.iter().flat_map(|binding|[binding.source_id.clone(),binding.destination_id.clone()]).collect::<Vec<_>>();
        let mut roots=HashSet::new();
        for (source_root,destination_root) in aliases.iter().map(|(a,b)|(a.as_str(),b.as_str())).chain(std::iter::once((source_root,destination_root))) {
            if source_root.is_empty()||destination_root.is_empty() { return Err(invalid("file move roots required")); }
            if !roots.insert(source_root) { continue; }
        audio_queue::remove_root_paths_except_conn(tx,source_root,state,&retained)?;

        let source_base = source_root.trim_end_matches('/');
        let source_prefix = format!("{source_base}/");
        let source_upper = format!("{source_base}0");
        let mut statement = tx.prepare(SELECT_ROOT_TAGS)?;
        let relations = statement.query_map(params![DataType::File,source_root,source_prefix,source_upper],|row|Ok((row.get::<_,String>(0)?,row.get::<_,String>(1)?,row.get::<_,String>(2)?)))?.collect::<plain_libs::rusqlite::Result<Vec<_>>>()?;
        drop(statement);
        if !relations.is_empty() && source_root!=destination_root {
            let mut moved = Vec::new();
            for (tag,key,created) in relations {
                let destination = if key==source_root { destination_root.to_owned() }
                    else { format!("{}/{}",destination_root.trim_end_matches('/'),&key[source_prefix.len()..]) };
                if destination!=key { moved.push((tag,destination,created,key)); }
            }
            let json = json_param(&moved)?;
            insert_tags(tx,&json)?;
            tx.execute("DELETE FROM tag_relations WHERE (tag_id,target_key) IN (SELECT value->>0,value->>3 FROM json_each(?))",[&json])?;
        }
        tx.execute("DELETE FROM image_embeddings WHERE path=?1 OR (path>=?2 AND path<?3)",params![source_root,source_prefix,source_upper])?;
        }

        Ok(bindings.len())
    })
}
const SELECT_ROOT_TAGS: &str = "SELECT tag_id,target_key,created_at FROM tag_relations
    WHERE target_key=?2 AND EXISTS (SELECT 1 FROM tags WHERE id=tag_relations.tag_id AND type=?1)
    UNION ALL
    SELECT tag_id,target_key,created_at FROM tag_relations
    WHERE target_key>=?3 AND target_key<?4 AND target_key<>?2
      AND EXISTS (SELECT 1 FROM tags WHERE id=tag_relations.tag_id AND type=?1)
    ORDER BY target_key";

fn insert_tags(tx: &plain_libs::rusqlite::Connection, tags: &str) -> plain_libs::rusqlite::Result<()> {
    tx.execute("INSERT INTO tag_relations(tag_id,target_key,created_at)
        SELECT value->>0,value->>1,value->>2 FROM json_each(?) WHERE true
        ON CONFLICT(tag_id,target_key) DO UPDATE SET created_at=min(tag_relations.created_at,excluded.created_at)",[tags])?;
    Ok(())
}

fn invalid(message: &str) -> DomainError {
    DomainError::Other(message.into())
}
#[cfg(test)]
#[path = "../../../../tests/plain-rs/unit/features/files/moves.rs"]
mod tests;
