use plain_libs::regex::{self, Regex};
use std::collections::HashSet;
use std::sync::OnceLock;
fn url_regex() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        regex::compile(r"(?i)https?://(?:[-\w.])+(?:\:[0-9]+)?(?:/(?:[\w/_.-]*(?:\?[\w&=%.+-]*)?(?:#[\w.-]*)?)?)?")
            .expect("url regex")
    })
}

/// Extract up to 5 distinct valid URLs from `text`. Mirrors
/// `LinkPreviewHelper.extractUrls`.
pub fn extract_urls(text: &str) -> Vec<String> {
    let mut seen = HashSet::new();
    let mut urls = Vec::new();
    for m in url_regex().find_iter(text) {
        let url = &text[m.range()];
        if is_valid_url(url) && seen.insert(url.to_string()) {
            urls.push(url.to_string());
            if urls.len() == 5 {
                break;
            }
        }
    }
    urls
}

pub fn is_valid_url(url: &str) -> bool {
    let Some((_, rest)) = url.split_once("://") else {
        return false;
    };
    let host = rest.split(['/', ':', '?', '#']).next().unwrap_or_default().trim_end_matches('.');
    if host.is_empty() || host.eq_ignore_ascii_case("localhost") {
        return false;
    }
    match host.parse::<std::net::Ipv4Addr>() {
        Ok(ip) => !ip.is_private() && !ip.is_loopback(),
        Err(_) => true,
    }
}

use crate::infrastructure::db::CHAT_COLS;
use crate::infrastructure::db::DChat;
use crate::infrastructure::db::Db;
use crate::infrastructure::db::now_iso;
use crate::infrastructure::db::row_to_chat;
use plain_libs::anyhow::{Result, bail};
use plain_libs::rusqlite::{OptionalExtension, params};
use plain_libs::serde_json::Value;
pub fn append(db: &Db, id: &str, text: &str, preview: &Value) -> Result<Option<DChat>> {
    db.with_conn(|conn| -> Result<Option<DChat>> {
        let tx = conn.unchecked_transaction()?;
        let Some(mut row) = tx
            .query_row(
                &format!("SELECT {CHAT_COLS} FROM chats WHERE id=?1"),
                [id],
                row_to_chat,
            )
            .optional()?
        else {
            return Ok(None);
        };
        let mut content: Value = plain_libs::serde_json::from_str(&row.content)?;
        if crate::features::chat::messages::content::plain_text(&content) != Some(text) {
            return Ok(None);
        }
        let mut previews = content["value"]["linkPreviews"]
            .as_array()
            .cloned()
            .unwrap_or_default();
        if previews.iter().any(|p| p["url"] == preview["url"]) {
            return Ok(None);
        }
        previews.push(preview.clone());
        content["value"]["linkPreviews"] = Value::Array(previews);
        row.content = content.to_string();
        row.updated_at = now_iso();
        if tx.execute(
            "UPDATE chats SET content=?2,updated_at=?3 WHERE id=?1",
            params![row.id, row.content, row.updated_at],
        )? != 1
        {
            bail!("Message update failed");
        }
        tx.commit()?;
        Ok(Some(row))
    })
}

#[cfg(test)]
#[path = "../../../../tests/plain-rs/unit/features/chat/link_preview.rs"]
mod tests;
