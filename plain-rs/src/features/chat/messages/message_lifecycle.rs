use crate::features::chat::attachments::app_file_store::content_refs;
use crate::features::chat::channels::chat_helper::ChannelDeliveryResult;
use crate::features::chat::channels::chat_helper::build_status_data_json;
use crate::features::chat::channels::chat_helper::compute_status;
use crate::features::chat::enums::ChannelStatus;
use crate::features::chat::enums::ChatStatus;
use crate::infrastructure::db::CHANNEL_COLS;
use crate::infrastructure::db::CHAT_COLS;
use crate::infrastructure::db::DChat;
use crate::infrastructure::db::Db;
use crate::infrastructure::db::chat_store::messages;
use crate::infrastructure::db::now_iso;
use crate::infrastructure::db::row_to_channel;
use crate::infrastructure::db::row_to_chat;
use plain_libs::anyhow::{Result, bail};
use plain_libs::rusqlite::{OptionalExtension, params};
use plain_libs::serde_json::Value;
use std::path::Path;
use sha2::{Digest, Sha256};
pub fn create(db: &Db, to_id: &str, channel_id: &str, content: &str) -> Result<DChat> {
    Ok(create_many(db, &[(to_id.to_owned(), channel_id.to_owned())], content)?.remove(0))
}
pub fn create_many(db: &Db, targets: &[(String, String)], content: &str) -> Result<Vec<DChat>> {
    let _files = db.app_files_lock()?;
    db.with_conn(|connection| {
        let tx = connection.unchecked_transaction()?;
        let rows = create_in_transaction(&tx, targets, content, None)?;
        tx.commit()?;
        Ok(rows)
    })
}
pub fn create_with_id(db: &Db, id: &str, target: (String, String), content: &str) -> Result<(DChat, bool)> {
    let _files = db.app_files_lock()?;
    db.with_conn(|connection| {
        let tx = connection.unchecked_transaction()?;
        let existing = tx.query_row(
            &format!("SELECT {CHAT_COLS} FROM chats WHERE id=?1"), [id], row_to_chat,
        ).optional()?;
        if let Some(chat) = existing {
            let mut previous: Value = plain_libs::serde_json::from_str(&chat.content)?;
            let next: Value = plain_libs::serde_json::from_str(content)?;
            super::content::remove_local_previews(&mut previous);
            if chat.from_id != "me" || chat.to_id != target.0
                || chat.channel_id.as_deref().unwrap_or_default() != target.1 || previous != next
            {
                bail!("Chat message ID is already in use");
            }
            return Ok((chat, false));
        }
        let row = create_in_transaction(&tx, &[target], content, Some(id))?.remove(0);
        tx.commit()?;
        Ok((row, true))
    })
}
pub fn forward_many(
    db: &Db,
    id: &str,
    targets: &[(String, String)],
    note: Option<&str>,
) -> Result<Vec<(DChat, Option<DChat>)>> {
    if targets.is_empty() {
        return Ok(vec![]);
    }
    let _files = db.app_files_lock()?;
    db.with_conn(|connection| {
        let tx = connection.unchecked_transaction()?;
        let content: String = tx
            .query_row("SELECT content FROM chats WHERE id=?1", [id], |row| {
                row.get(0)
            })
            .optional()?
            .ok_or_else(|| plain_libs::anyhow::anyhow!("Message unavailable"))?;
        let originals = create_in_transaction(&tx, targets, &content, None)?;
        let mut notes = match note.map(str::trim).filter(|note| !note.is_empty()) {
            Some(text) => {
                let note = plain_libs::serde_json::json!({
                    "type": "MESSAGE",
                    "value": {"text": text, "format": "PLAIN", "items": []}
                });
                create_in_transaction(&tx, targets, &note.to_string(), None)?
            }
            None => vec![],
        }
        .into_iter();
        tx.commit()?;
        Ok(originals.into_iter().map(|row| (row, notes.next())).collect())
    })
}
fn create_in_transaction(
    tx: &plain_libs::rusqlite::Transaction<'_>,
    targets: &[(String, String)],
    content: &str,
    id: Option<&str>,
) -> Result<Vec<DChat>> {
    messages::validate_content(content)?;
    let mut chats = Vec::with_capacity(targets.len());
    for (to, channel) in targets {
        if !to.is_empty() && !channel.is_empty() {
            bail!("Ambiguous chat target");
        }
        let id = id.map_or_else(crate::features::record_id::generate, str::to_owned);
        let mut chat = DChat::with_id(id, "me", to, channel, content);
        if !channel.is_empty() || (!to.is_empty() && to != "local") {
            chat.status = ChatStatus::Pending;
        }
        chats.push(chat);
    }
    let refs = content_refs::collect(
        &plain_libs::serde_json::from_str(content)?,
    );
    for chat in &chats {
        content_refs::claim(tx, refs.clone())?;
        tx.execute("INSERT INTO chats(id,from_id,to_id,channel_id,content,status,status_data,created_at,updated_at) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9)",params![chat.id,chat.from_id,chat.to_id,chat.channel_id.as_deref().filter(|value|!value.is_empty()),chat.content,chat.status,chat.status_data.as_deref().filter(|value|!value.is_empty()),chat.created_at,chat.updated_at])?;
    }
    Ok(chats)
}
pub fn update(
    db: &Db,
    directory: &Path,
    id: &str,
    content: &str,
) -> Result<(DChat, bool)> {
    let content = messages::validate_content(content)?;
    if content["type"] != "MESSAGE" {
        bail!("Only chat messages can be updated");
    }
    let _files = db.app_files_lock()?;
    let mut staged = Vec::new();
    let result = db.with_conn(|conn| {
        let tx = conn.unchecked_transaction()?;
        let mut row = tx
            .query_row(
                &format!("SELECT {CHAT_COLS} FROM chats WHERE id=?1"),
                [id],
                row_to_chat,
            )
            .optional()?
            .ok_or_else(|| plain_libs::anyhow::anyhow!("Message unavailable"))?;
        if row.from_id != "me" {
            bail!("Only messages sent by this device can be updated");
        }
        let old: Value = plain_libs::serde_json::from_str(&row.content)?;
        if old["type"] != "MESSAGE" {
            bail!("Only chat messages can be updated");
        }

        let previous = &old["value"];
        let previous_items = previous["items"].as_array().into_iter().flatten();
        for item in content["value"]["items"].as_array().into_iter().flatten() {
            let uri = item["attachment"]["uri"].as_str().unwrap_or_default();
            if let Some(fid) = uri.strip_prefix("fid:") {
                if fid.split('.').next().unwrap_or_default().is_empty() {
                    bail!("Invalid app file reference");
                }
            } else if !previous_items.clone().any(|existing| existing["attachment"]["uri"] == uri) {
                bail!("New attachments must use an app file reference");
            }
        }

        let mut next = content["value"].clone();
        retain_matching_previews(&mut next, previous);
        let mut content = old.clone();
        content["value"] = next;
        if content == old {
            return Ok((row, false));
        }

        let before = content_refs::collect(&old);
        let after = content_refs::collect(&content);
        let added = after.iter().filter_map(|(id, count)| {
            let delta = count - before.get(id).copied().unwrap_or_default();
            (delta > 0).then(|| (id.clone(), delta))
        }).collect();
        let removed = before.into_iter().filter_map(|(id, count)| {
            let delta = count - after.get(&id).copied().unwrap_or_default();
            (delta > 0).then_some((id, delta))
        }).collect();
        content_refs::claim(&tx, added)?;
        content_refs::release(&tx, directory, removed, &mut staged)?;
        row.content = content.to_string();
        row.updated_at = now_iso();
        tx.execute(
            "UPDATE chats SET content=?2,updated_at=?3 WHERE id=?1",
            params![row.id, row.content, row.updated_at],
        )?;
        tx.commit()?;
        Ok((row, true))
    });
    content_refs::finish(result, staged)
}
fn retain_matching_previews(next: &mut Value, previous: &Value) {
    let urls = if next["format"] == "PLAIN" {
        crate::features::chat::link_preview::extract_urls(next["text"].as_str().unwrap_or_default())
    } else {
        Vec::new()
    };
    if let Some(previews) = previous["linkPreviews"].as_array() {
        next["linkPreviews"] = Value::Array(previews.iter().filter(|preview| {
            preview["url"].as_str().is_some_and(|url| urls.iter().any(|candidate| candidate == url))
        }).cloned().collect());
    }
}

pub fn update_received(
    db: &Db,
    from_id: &str,
    id: &str,
    text: Option<&str>,
    format: Option<&str>,
) -> Result<(DChat, bool)> {
    db.with_conn(|conn| {
        let tx = conn.unchecked_transaction()?;
        let mut row = tx.query_row(
            &format!("SELECT {CHAT_COLS} FROM chats WHERE id=?1 AND from_id=?2 AND to_id='me' AND channel_id IS NULL"),
            params![id, from_id], row_to_chat,
        ).optional()?.ok_or_else(|| plain_libs::anyhow::anyhow!("Message unavailable"))?;
        let previous: Value = plain_libs::serde_json::from_str(&row.content)?;
        if previous["type"] != "MESSAGE" {
            bail!("Only chat messages can be updated");
        }
        let mut content = previous.clone();
        if let Some(text) = text {
            content["value"]["text"] = text.into();
        }
        if let Some(format) = format {
            content["value"]["format"] = format.into();
        }
        retain_matching_previews(&mut content["value"], &previous["value"]);
        if content == previous {
            return Ok((row, false));
        }
        row.content = content.to_string();
        messages::validate_content(&row.content)?;
        row.updated_at = now_iso();
        tx.execute("UPDATE chats SET content=?2,updated_at=?3 WHERE id=?1",
            params![id, row.content, row.updated_at])?;
        tx.commit()?;
        Ok((row, true))
    })
}

pub fn receive(
    db: &Db,
    actor: &str,
    from_id: &str,
    channel_id: &str,
    message_id: &str,
    content: &str,
) -> Result<(DChat, bool)> {
    if message_id.is_empty() {
        bail!("Missing signed message ID");
    }
    let target = (!channel_id.is_empty()).then_some(channel_id);
    let scope = if target.is_some() { "channel" } else { "direct" };
    let input = plain_libs::serde_json::to_vec(&(scope, channel_id, from_id, message_id))?;
    let receipt = plain_libs::utils::base64::base64_encode(&Sha256::digest(input));
    db.with_conn(|c| -> Result<(DChat, bool)> {
        let tx = c.unchecked_transaction()?;
        if !tx.query_row("SELECT EXISTS(SELECT 1 FROM peers WHERE id=?1)", [from_id], |row| row.get::<_, bool>(0))? {
            bail!("Invalid peer");
        }
        if let Some(id) = target {
            let channel = tx
                .query_row(&format!("SELECT {CHANNEL_COLS} FROM chat_channels WHERE id=?1"), [id], row_to_channel)
                .optional()?
                .ok_or_else(|| plain_libs::anyhow::anyhow!("Unknown channel"))?;
            let joined = channel.joined_member_ids();
            if channel.status != ChannelStatus::Joined
                || !joined.iter().any(|id| id == from_id)
                || !joined.iter().any(|id| id == actor)
            {
                bail!("Channel member not joined");
            }
        }
        let parsed = messages::validate_content(content)?;
        if parsed["type"] == "MESSAGE" && parsed["value"].get("linkPreviews").is_some() {
            bail!("Peer messages cannot include local link previews");
        }
        if tx.execute("INSERT INTO chat_receipts(receipt_id,peer_id) VALUES(?1,?2) ON CONFLICT(receipt_id) DO NOTHING",
            params![receipt, from_id])? == 0
        {
            let chat = tx.query_row(
                &format!("SELECT {CHAT_COLS} FROM chats WHERE id=?1 AND from_id=?2 AND channel_id IS ?3"),
                params![message_id, from_id, target],
                row_to_chat,
            ).optional()?.ok_or_else(|| plain_libs::anyhow::anyhow!("Message unavailable"))?;
            tx.commit()?;
            return Ok((chat, false));
        }
        let chat = DChat::with_id(
            message_id.to_owned(), from_id, if target.is_some() { "" } else { "me" },
            channel_id, content,
        );
        tx.execute("INSERT INTO chats(id,from_id,to_id,channel_id,content,status,status_data,created_at,updated_at) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9)",
            params![chat.id,chat.from_id,chat.to_id,chat.channel_id.as_deref().filter(|value|!value.is_empty()),chat.content,chat.status,chat.status_data.as_deref().filter(|value|!value.is_empty()),chat.created_at,chat.updated_at])?;
        tx.commit()?;
        Ok((chat, true))
    })
}

pub(crate) fn fail_interrupted_deliveries(db: &Db) -> Result<()> {
    db.with_conn(|conn| {
        conn.execute(
            "UPDATE chats SET status=?1,updated_at=?2 WHERE from_id='me' AND status=?3",
            params![ChatStatus::Failed, now_iso(), ChatStatus::Pending],
        )?;
        Ok(())
    })
}

#[derive(serde::Deserialize)]
struct StatusData {
    results: Option<Vec<ChannelDeliveryResult>>,
}
pub fn delivery(
    db: &Db,
    id: &str,
    results: Option<Vec<ChannelDeliveryResult>>,
    retry: bool,
) -> Result<Option<DChat>> {
    delivery_impl(db, id, results, retry, None, false)
}
pub(crate) fn write_delivery(
    db: &Db, chat: &DChat, results: Option<Vec<ChannelDeliveryResult>>, pending: bool,
) -> Result<Option<DChat>> {
    delivery_impl(db, &chat.id, results, false, Some(&chat.content), pending)
}

pub(crate) fn previous_delivery_results(chat: &DChat, targets: &[String]) -> Result<Vec<ChannelDeliveryResult>> {
    let Some(data) = chat.status_data.as_deref() else {
        return Ok(Vec::new());
    };
    let previous: StatusData = plain_libs::serde_json::from_str(data)?;
    Ok(previous.results.unwrap_or_default().into_iter().filter(|result| !targets.contains(&result.peer_id)).collect())
}
fn delivery_impl(
    db: &Db,
    id: &str,
    results: Option<Vec<ChannelDeliveryResult>>,
    retry: bool,
    expected_content: Option<&str>,
    pending: bool,
) -> Result<Option<DChat>> {
    db.with_conn(|c| -> Result<Option<DChat>> {
        let tx = c.unchecked_transaction()?;
        let Some(mut chat) = tx
            .query_row(
                &format!("SELECT {CHAT_COLS} FROM chats WHERE id=?1"),
                [id],
                row_to_chat,
            )
            .optional()?
        else {
            return Ok(None);
        };
        if let Some(expected) = expected_content {
            let mut current: Value = plain_libs::serde_json::from_str(&chat.content)?;
            let mut expected: Value = plain_libs::serde_json::from_str(expected)?;
            super::content::remove_local_previews(&mut current);
            super::content::remove_local_previews(&mut expected);
            if current != expected || chat.from_id != "me" {
                bail!("Message content changed during delivery");
            }
        }
        let (status, data) = if let Some(mut results) = results {
            let mut ids = std::collections::HashSet::new();
            if results
                .iter()
                .any(|r| r.peer_id.is_empty() || !ids.insert(r.peer_id.clone()))
            {
                bail!("Invalid delivery recipients");
            }
            if let Some(data) = chat.status_data.as_deref().filter(|_| retry) {
                let old: StatusData = plain_libs::serde_json::from_str(data)?;
                let mut merged: Vec<_> = old
                    .results
                    .unwrap_or_default()
                    .into_iter()
                    .filter(|r| !ids.contains(&r.peer_id))
                    .collect();
                merged.append(&mut results);
                results = merged;
            }
            (if pending { ChatStatus::Pending } else { compute_status(&results) }, build_status_data_json(&results))
        } else {
            (ChatStatus::Failed, String::new())
        };
        chat.status = status;
        chat.status_data = (!data.is_empty()).then_some(data);
        chat.updated_at = now_iso();
        tx.execute(
            "UPDATE chats SET status=?2,status_data=?3,updated_at=?4 WHERE id=?1",
            params![
                chat.id,
                chat.status,
                chat.status_data
                    .as_deref()
                    .filter(|value| !value.is_empty()),
                chat.updated_at
            ],
        )?;
        tx.commit()?;
        Ok(Some(chat))
    })
}
#[cfg(test)]
#[path = "../../../../../tests/plain-rs/unit/features/chat/messages/message_lifecycle.rs"]
mod tests;
