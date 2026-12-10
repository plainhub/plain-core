use super::super::inputs::ChatContentInput;
use super::super::{ChatItem, item};
use crate::server::ServerState;
use plain_graphql::{Context, ID, Object};
use plain_rs::features::services::chat::chat_actions;

#[derive(Default)]
pub struct ChatHostMutation;

#[Object]
impl ChatHostMutation {
    async fn send_chat_items(
        &self,
        ctx: &Context<'_>,
        id: ID,
        targets: Vec<String>,
        content: ChatContentInput,
    ) -> plain_graphql::Result<Vec<ChatItem>> {
        let state = ctx.data::<ServerState>()?;
        let id = plain_rs::features::record_id::parse(id.as_str())
            .ok_or_else(|| plain_graphql::Error::new("Expected a UUIDv7 message ID"))?
            .into_string();
        let [target] = chat_actions::validate_targets(&targets)?.try_into()
            .map_err(|_| plain_graphql::Error::new("Send one message to one chat target"))?;
        let content = match (content.message, content.share) {
            (Some(message), None) => {
                let message = super::super::content::ChatContent::Message(message.into());
                if super::super::has_channel_target(&targets) {
                    super::super::authorize_attachment_import(ctx, &message)?;
                }
                plain_libs::serde_json::to_string(&message)?
            }
            (None, Some(share)) => {
                plain_rs::features::services::chat::share_card::content(
                    state,
                    ctx.data::<std::sync::Arc<plain_rs::features::files::shares::Service>>()?.clone(),
                    share.share_id.to_string(),
                ).await?
            }
            _ => return Err("Exactly one chat content field required".into()),
        };
        Ok(vec![item(&chat_actions::send_with_id(state, &id, target, &content).await?)?])
    }

    async fn forward_chat_item(
        &self,
        ctx: &Context<'_>,
        id: ID,
        targets: Vec<String>,
        note: Option<String>,
    ) -> plain_graphql::Result<Vec<ChatItem>> {
        super::super::authorize_stored_attachment_import(ctx, id.as_str(), Some(&targets))?;
        Ok(chat_actions::forward_many(
            ctx.data::<ServerState>()?,
            id.as_str(),
            targets,
            note.as_deref(),
        )
        .await?
        .iter()
        .map(item)
        .collect::<plain_graphql::Result<Vec<_>>>()?)
    }
    async fn update_chat_item(
        &self,
        ctx: &Context<'_>,
        id: ID,
        content: ChatContentInput,
    ) -> plain_graphql::Result<ChatItem> {
        let state = ctx.data::<ServerState>()?;
        let Some(message) = content.message else {
            return Err("Only chat messages can be updated".into());
        };
        let content = plain_libs::serde_json::to_string(
            &super::super::content::ChatContent::Message(message.into()),
        )?;
        let (chat, changed) = plain_rs::features::chat::messages::message_lifecycle::update(
            &state.db, &state.directory, id.as_str(), &content,
        )?;
        if changed {
            chat_actions::committed(state, &chat, plain_rs::features::chat::events::WS_MESSAGE_UPDATED);
        }
        if chat.channel_id.is_none() && !chat.to_id.is_empty() && chat.to_id != "local"
            && chat.status == plain_rs::features::chat::enums::ChatStatus::Sent
        {
            chat_actions::sync_private_edit(state, &chat).await?;
        }
        item(&chat)
    }
}
