use super::events;
use super::models::{ActionCompletion, FeedSyncChange, MediaChange, UploadMergeResult};
use crate::graphql::resolvers::bookmarks::bookmark_types::Bookmark;
use crate::graphql::resolvers::media::types::FileIndexScanProgress;
use futures_util::stream::BoxStream;
use plain_graphql::{Context, Result, Subscription};

#[derive(Default)]
pub struct LibrarySubscriptions;
#[Subscription]
impl LibrarySubscriptions {
    async fn action_finished(
        &self,
        ctx: &Context<'_>,
    ) -> Result<BoxStream<'static, Result<ActionCompletion>>> {
        events::stream(ctx, plain_rs::infrastructure::events::ACTION_FINISHED).await
    }
    async fn audio_queue_changed(&self, ctx: &Context<'_>) -> Result<BoxStream<'static, Result<bool>>> {
        events::stream(ctx, "AUDIO_QUEUE_CHANGED").await
    }
    async fn media_updated(
        &self,
        ctx: &Context<'_>,
    ) -> Result<BoxStream<'static, Result<MediaChange>>> {
        events::stream(ctx, plain_rs::infrastructure::events::MEDIA_UPDATED).await
    }
    async fn file_index_scan_progress_updated(
        &self,
        ctx: &Context<'_>,
    ) -> Result<BoxStream<'static, Result<FileIndexScanProgress>>> {
        events::stream(ctx, "MEDIA_SCAN_PROGRESS").await
    }
    async fn bookmarks_updated(
        &self,
        ctx: &Context<'_>,
    ) -> Result<BoxStream<'static, Result<Vec<Bookmark>>>> {
        events::stream(ctx, "BOOKMARK_UPDATED").await
    }
    async fn feeds_fetched(
        &self,
        ctx: &Context<'_>,
    ) -> Result<BoxStream<'static, Result<FeedSyncChange>>> {
        events::stream(ctx, "FEEDS_FETCHED").await
    }
    async fn upload_merge_result(
        &self,
        ctx: &Context<'_>,
    ) -> Result<BoxStream<'static, Result<UploadMergeResult>>> {
        events::stream(ctx, "UPLOAD_MERGE_RESULT").await
    }
}
