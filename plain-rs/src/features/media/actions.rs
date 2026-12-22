use crate::features::enums::DataType;
use crate::features::media::audio::queue as audio_queue;
use crate::infrastructure::db::Db;
use crate::infrastructure::error::DomainError;
use crate::infrastructure::error::DomainResult;
use plain_libs::rusqlite::{Transaction, params, Error::InvalidQuery};
use crate::infrastructure::db::{files, json_param};
use std::collections::HashSet;
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "graphql", derive(plain_graphql::Enum))]
#[cfg_attr(feature = "graphql", graphql(name = "MediaAction"))]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum Action {
    Trash,
    Restore,
    Delete,
    Move,
}
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Item {
    pub id: String,
    pub path: String,
    pub destination_path: String,
    pub destination_id: Option<String>,
}
#[derive(Debug, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Outcome {
    pub successful: Vec<Item>,
    pub failed_ids: Vec<String>,
}
pub fn validate(
    kind: DataType,
    action: Action,
    requested: &[String],
    outcome: &Outcome,
) -> DomainResult<()> {
    if !matches!(
        kind,
        DataType::Audio | DataType::Video | DataType::Image | DataType::Doc
    ) || requested.len() > 500
    {
        return Err(invalid("invalid media action"));
    }
    let expected = requested.iter().collect::<HashSet<_>>();
    if expected.len() != requested.len() || requested.iter().any(|id| id.is_empty()) {
        return Err(invalid("invalid media selection"));
    }
    let mut actual = HashSet::new();
    for item in &outcome.successful {
        if !expected.contains(&item.id)
            || item.path.is_empty()
            || !actual.insert(&item.id)
            || (action == Action::Move && item.destination_path.is_empty())
        {
            return Err(invalid("invalid media action receipt"));
        }
    }
    for id in &outcome.failed_ids {
        if !expected.contains(id) || !actual.insert(id) {
            return Err(invalid("invalid media failure receipt"));
        }
    }
    if actual.len() != expected.len() {
        return Err(invalid("incomplete media action receipt"));
    }
    Ok(())
}
pub fn cleanup(
    db: &Db,
    kind: DataType,
    action: Action,
    successful: &[Item],
) -> DomainResult<usize> {
    if !matches!(
        kind,
        DataType::Audio | DataType::Video | DataType::Image | DataType::Doc | DataType::File
    ) {
        return Err(invalid("unsupported media kind"));
    }
    if successful.is_empty() {
        return Ok(successful.len());
    }
    let ids = plain_libs::serde_json::to_string(&successful.iter().map(|item| &item.id).collect::<Vec<_>>())
        .map_err(|e| invalid(&e.to_string()))?;
    db.audio_transaction(|tx, state| {
        update_catalog(tx,kind,action,successful,&ids)?;
        // Image tag counts include every relation, so unlink on successful trash before returning.
        if action == Action::Delete || (kind == DataType::Image && action == Action::Trash) {
            tx.execute(
                "DELETE FROM tag_relations WHERE EXISTS(SELECT 1 FROM tags WHERE id=tag_relations.tag_id AND type=?1)
                 AND target_key IN (SELECT value FROM json_each(?2))",
                params![kind, ids],
            )?;
        }
        if action==Action::Delete {
            if kind==DataType::Audio {
                let paths = successful.iter().map(|item| item.path.clone()).collect::<Vec<_>>();
                audio_queue::remove_paths_conn(tx,&paths,state,successful.iter().map(|item|item.id.clone()))?;
            } else if kind==DataType::Video {
                tx.execute("DELETE FROM media_play_history WHERE rowid IN (SELECT h.rowid FROM json_each(?) j CROSS JOIN media_play_history h ON h.file_id=j.value WHERE h.media_type='VIDEO')",[&ids])?;
            }
        }
        if kind==DataType::Image && matches!(action,Action::Delete|Action::Move) {
            tx.execute("DELETE FROM image_embeddings WHERE file_id IN (SELECT value FROM json_each(?1))",[&ids])?;
        }
        if kind==DataType::Audio && action==Action::Trash && successful.iter().any(|item|state.current_file_id.as_deref()==Some(&item.id)) { state.select("")?; }
        if kind==DataType::Audio && action==Action::Move {
            if let Some(item)=successful.iter().find(|item|item.path==state.playback.path) {
                crate::infrastructure::db::audio_queue::io::save_current(tx,&item.destination_path,state)?;
                state.select(&item.destination_path)?;
            }
        }

        Ok(successful.len())
    })
}
fn update_catalog(tx: &Transaction<'_>, kind: DataType, action: Action, items: &[Item], ids: &str) -> plain_libs::rusqlite::Result<()> {
    let mut volumes = files::VolumeBindings::default();
    let mut removed = Vec::new();
    let mut photos = Vec::new();
    let mut moves = Vec::new();
    let mut statement = tx.prepare("SELECT j.key,c.path,c.original_path,c.trashed,c.volume_id
        FROM json_each(?1) j CROSS JOIN file_catalog c ON c.id=j.value WHERE c.data_type=?2")?;
    let mut rows = statement.query(params![ids,kind.kind()])?;
    while let Some(row) = rows.next()? {
        let item = &items[row.get::<_,i64>(0)? as usize];
        let path: String = row.get(1)?;
        let trashed: bool = row.get(3)?;
        if path != item.path {
            if path == item.destination_path && matches!((action,trashed),(Action::Trash,true)|(Action::Restore,false)) { continue; }
            return Err(InvalidQuery);
        }
        if action == Action::Delete {
            removed.push(&item.id);
            continue;
        }
        let photo = path.starts_with("ph://");
        match action {
            Action::Trash if !trashed => (),
            Action::Restore if trashed => (),
            Action::Move if !photo && !trashed && !item.destination_path.is_empty() => (),
            _ => return Err(InvalidQuery),
        }
        if photo { photos.push(&item.id); continue; }
        let destination = if !item.destination_path.is_empty() { item.destination_path.clone() }
            else if action == Action::Trash { path } else { row.get::<_,Option<String>>(2)?.ok_or(InvalidQuery)? };
        let location = files::locate(&destination)?;
        let (volume,relative) = volumes.bind(tx,&location)?;
        if action == Action::Trash && volume != row.get::<_,String>(4)? { return Err(InvalidQuery); }
        let name = location.path.file_name().and_then(|name|name.to_str()).ok_or(InvalidQuery)?.to_owned();
        moves.push((&item.id,volume,relative,name));
    }
    let time = (action==Action::Trash).then(plain_libs::utils::dbtime::now_iso);
    if !removed.is_empty() {
        tx.execute("DELETE FROM files WHERE id IN (SELECT value FROM json_each(?))",[json_param(&removed)?])?;
    }
    if !photos.is_empty() {
        tx.execute("UPDATE files SET trashed_at=?2,original_path=CASE WHEN ?2 IS NOT NULL THEN path END
            WHERE id IN (SELECT value FROM json_each(?1))",params![json_param(&photos)?,time])?;
    }
    if !moves.is_empty() {
        tx.execute("UPDATE files SET volume_id=j.value->>1,path=j.value->>2,file_name=j.value->>3,trashed_at=?2,
            original_path=CASE WHEN ?2 IS NOT NULL THEN files.path END,missing=0 FROM json_each(?1) j WHERE files.id=j.value->>0",
            params![json_param(&moves)?,time])?;
    }
    Ok(())
}

fn invalid(message: &str) -> DomainError {
    DomainError::Other(message.into())
}
#[cfg(test)]
#[path = "../../../../tests/plain-rs/unit/features/media/actions.rs"]
mod tests;
