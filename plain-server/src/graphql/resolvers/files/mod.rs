pub mod app_files;
pub mod tasks;

pub mod operations;
pub mod types;

pub mod query;
pub(crate) mod trash;

use plain_rs::features::services::files::{platform::FilePlatform, restricted::RestrictedFiles};

async fn restricted<'a>(
    ctx: &plain_graphql::Context<'_>,
    paths: impl IntoIterator<Item = &'a str>,
) -> plain_graphql::Result<Option<RestrictedFiles>> {
    let platform = ctx.data::<std::sync::Arc<FilePlatform>>()?;
    Ok(RestrictedFiles::select(platform, crate::http::auth::public_gate::is_local(ctx), paths).await?)
}
