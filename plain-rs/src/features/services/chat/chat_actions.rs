use crate::features::chat::attachments::app_file_store;
use crate::features::chat::events;
use crate::features::chat::messages::{content::plain_text, message_lifecycle};
use crate::features::chat::messages::target as message_target;
use crate::infrastructure::db::DChat;
use crate::infrastructure::events::WsEvent;
use crate::runtime::Runtime as CoreRuntime;
use plain_libs::anyhow::{Result, ensure};
use plain_libs::serde_json::{Value, json};
use plain_libs::utils::uuid::Uuid;
pub fn committed(state: &CoreRuntime, chat: &DChat, event: &'static str) {
    state.previews.request(&chat.id);
    let _ = state.events.send(WsEvent::broadcast(
        event,
        json!([crate::features::chat::service::chat_to_json(chat)]).to_string(),
    ));
}
pub async fn deliver(state: &CoreRuntime, row: DChat) -> Result<DChat> {
    if row.channel_id.is_none() && (row.to_id.is_empty() || row.to_id == "local") {
        return Ok(row);
    }
    crate::features::services::chat::chat_delivery::deliver(state, &row.id)
        .await?
        .chat
        .ok_or_else(|| plain_libs::anyhow::anyhow!("Message removed"))
}
pub async fn sync_private_edit(state: &CoreRuntime, chat: &DChat) -> Result<()> {
    use crate::infrastructure::db::chat_store::peers;
    use crate::infrastructure::transport::contract::peer_request;
    let peer = peers::get(&state.db, &chat.to_id)?
        .ok_or_else(|| plain_libs::anyhow::anyhow!("Peer unavailable"))?;
    let key = peer.outgoing_key("").map_err(plain_libs::anyhow::Error::msg)?;
    let content: Value = plain_libs::serde_json::from_str(&chat.content)?;
    let request = peer_request(
        "mutation UpdateChatItem($id: ID!, $content: ChatContentInput!) { updateChatItem(id: $id, content: $content) { id } }",
        json!({"id":chat.id, "content":{"message":{"text":content["value"]["text"].as_str().unwrap_or(""), "format":content["value"]["format"]}}}),
    ).map_err(plain_libs::anyhow::Error::msg)?;
    let reply = crate::features::services::peers::peer_transport::send(state, &peer, "", &key, &request)
        .await.map_err(plain_libs::anyhow::Error::msg)?;
    if let Some(error) = reply["errors"][0]["message"].as_str() {
        plain_libs::anyhow::bail!("Peer edit not confirmed: {error}");
    }
    ensure!(reply["data"]["updateChatItem"]["id"].as_str() == Some(chat.id.as_str()), "Peer edit not confirmed");
    Ok(())
}

fn create_outgoing(
    state: &CoreRuntime,
    id: Uuid,
    target: (String, String),
    content: &str,
) -> Result<(DChat, bool)> {
    let message_id = id.into_string();
    let envelope: Value = plain_libs::serde_json::from_str(content)?;
    if let Some(text) = plain_text(&envelope)
        && envelope["value"]["items"].as_array().is_some_and(Vec::is_empty)
        && text.encode_utf16().nth(2048).is_some()
        && !text.trim().is_empty()
    {
        let summary: String = text.chars().scan(0, |units, ch| {
            *units += ch.len_utf16();
            (*units <= 250).then_some(ch)
        }).collect();
        let file = app_file_store::import_bytes(&state.db, &state.directory, text.as_bytes(), "text/plain")?;
        // The UUIDv7 timestamp keeps the filename stable across retries.
        let timestamp = id.as_u128() >> 80;
        let attachment = json!({
            "id": message_id, "uri": format!("fid:{}", file.fid_suffix),
            "fileName": format!("message-{timestamp}.txt"), "size": text.len(), "summary": summary,
        });
        let converted = json!({"type":"MESSAGE","value":{
            "format":"PLAIN","items":[{"type":"FILE","attachment":attachment}]
        }});
        let result = message_lifecycle::create_with_id(&state.db, &message_id, target, &converted.to_string());
        if !matches!(result, Ok((_, true))) {
            app_file_store::release_unbound(&state.db, &state.directory, [(file.id, 1)].into())?;
        }
        return result;
    }
    message_lifecycle::create_with_id(&state.db, &message_id, target, content)
}

pub async fn send_with_id(state: &CoreRuntime, id: Uuid, target: (String, String), content: &str) -> Result<DChat> {
    let (row, created) = create_outgoing(state, id, target, content)?;
    if !created {
        return Ok(row);
    }
    committed(state, &row, events::WS_MESSAGE_CREATED);
    deliver(state, row).await
}

pub fn forward_many(
    state: &CoreRuntime,
    id: &str,
    targets: Vec<String>,
    note: Option<&str>,
) -> Result<Vec<DChat>> {
    let targets = validate_targets(&targets)?;
    let rows = message_lifecycle::forward_many(
        &state.db, id, &targets, note,
    )?;
    let mut committed_rows = Vec::new();
    for (original, note) in rows {
        let mut pending = Vec::new();
        for row in std::iter::once(original).chain(note) {
            committed(state, &row, events::WS_MESSAGE_CREATED);
            if row.status == crate::features::chat::enums::ChatStatus::Pending {
                pending.push(row.id.clone());
            }
            committed_rows.push(row);
        }
        if !pending.is_empty() {
            let state = state.clone();
            tokio::spawn(async move {
                for id in pending {
                    if let Err(error) = super::chat_delivery::deliver(&state, &id).await {
                        log::warn!("Committed forward did not reach a final delivery state: {error}");
                    }
                }
            });
        }
    }
    Ok(committed_rows)
}

pub fn validate_targets(targets: &[String]) -> Result<Vec<(String, String)>> {
    ensure!(targets.len() <= 128, "Too many share targets");
    targets
        .iter()
        .map(|target| message_target::parse(target))
        .collect()
}

pub fn delete_query(state: &CoreRuntime, query: &str) -> Result<usize> {
    ensure!(!query.trim().is_empty(), "explicit query required");
    let ids = crate::infrastructure::db::chat_store::messages::ids(&state.db, query)?;
    delete(state, ids)
}

fn delete(state: &CoreRuntime, ids: Vec<String>) -> Result<usize> {
    let count = crate::features::chat::attachments::app_file_store::chat_deletion::delete(
        &state.db,
        &state.directory,
        crate::features::chat::attachments::app_file_store::chat_deletion::Selection::Ids(&ids),
    )?;
    let _ = state.events.send(WsEvent::broadcast(
        events::WS_MESSAGE_DELETED,
        json!(format!("ids={}", ids.join(","))).to_string(),
    ));
    Ok(count)
}

pub async fn retry(
    state: &CoreRuntime,
    id: String,
    recipient_ids: Option<Vec<String>>,
) -> Result<DChat> {
    let (sender, receiver) = tokio::sync::oneshot::channel();
    let sender = std::sync::Arc::new(std::sync::Mutex::new(Some(sender)));
    let state = state.clone();
    tokio::spawn(async move {
        let mut stop = state.stop.clone();
        let result = tokio::select! {
            _=stop.changed()=>Err(plain_libs::anyhow::anyhow!("Chat service stopped")),
            result=crate::features::services::chat::chat_delivery::deliver_observed(&state,&id,recipient_ids,crate::infrastructure::transport::router::Attempt::Retry,|chat| {
                if let Some(sender)=sender.lock().unwrap().take() {let _=sender.send(Ok(chat.clone()));}
            })=>result.and_then(|receipt|receipt.chat.ok_or_else(||plain_libs::anyhow::anyhow!("Message unavailable"))),
        };
        if let Some(sender) = sender.lock().unwrap().take() {
            let _ = sender.send(result);
        }
    });
    receiver.await?
}
