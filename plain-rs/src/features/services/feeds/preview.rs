use crate::features::feeds::error::FeedOperationErrorCode;
use crate::features::feeds::require_url;
use crate::features::services::feeds::fetch_text;
use crate::features::services::feeds::parse_feed;
use crate::infrastructure::db::Db;
use crate::infrastructure::error::DomainResult;

pub async fn title(db: &Db, url: &str) -> DomainResult<String> {
    require_url(url)?;
    if db.feed_get_by_url(url)?.is_some() {
        return Err(FeedOperationErrorCode::FeedAlreadyExists.into());
    }
    Ok(parse_feed(&fetch_text(url, 4 * 1024 * 1024).await?)?.title)
}

#[cfg(test)]
#[path = "../../../../../tests/plain-rs/unit/features/services/feeds/preview.rs"]
mod tests;
