use super::Guest;
use plain_graphql::{Context, Object, SimpleObject};
use plain_rs::features::files::shares::Service;
use plain_rs::infrastructure::types::{Instant, Long};

#[derive(SimpleObject)]
struct SharedFile {
    name: String,
    relative_path: String,
    is_dir: bool,
    size: Long,
    mime_type: String,
    has_thumb: bool,
    created_at: Option<Instant>,
    updated_at: Instant,
}

#[derive(SimpleObject)]
struct SharedInfo {
    name: String,
    read_only: bool,
    requires_password: bool,
    expires_at: Option<Instant>,
    url_token: String,
    entries: Vec<SharedFile>,
}

pub(crate) struct Query;

#[Object]
impl Query {
    async fn shared_info(
        &self,
        ctx: &Context<'_>,
        relative_path: Option<String>,
        password: Option<String>,
    ) -> plain_graphql::Result<SharedInfo> {
        let guest = ctx.data::<Guest>()?;
        let service = Service::new(guest.state.db.clone(), guest.state.prefs.clone());
        let share = service
            .active(&guest.id, true)?
            .ok_or_else(|| plain_graphql::Error::new("share inactive"))?;
        if !share.password.is_empty() {
            use subtle::ConstantTimeEq;
            if !bool::from(
                share
                    .password
                    .as_bytes()
                    .ct_eq(password.as_deref().unwrap_or_default().as_bytes()),
            ) {
                return Err(plain_graphql::Error::new("Invalid share password"));
            }
        }
        let id = guest.id.clone();
        let path = relative_path.unwrap_or_default();
        let (share, roots) = if path.is_empty() && !ctx.look_ahead().field("entries").exists() {
            (share, Vec::new())
        } else {
            tokio::task::spawn_blocking(move || service.browse(&id, &path))
                .await
                .map_err(plain_graphql::Error::from)?
                .map_err(plain_graphql::Error::from)?
        };
        let mut entries = Vec::new();
        for root in roots {
            let name = root
                .virtual_path
                .trim_end_matches('/')
                .rsplit('/')
                .next()
                .unwrap_or_default()
                .to_owned();
            let ext = name
                .rsplit('.')
                .next()
                .unwrap_or_default()
                .to_ascii_lowercase();
            let has_thumb = !root.is_dir
                && [
                    "jpg", "png", "jpeg", "bmp", "webp", "heic", "heif", "apng", "avif", "gif",
                    "tiff", "tif", "svg",
                ]
                .contains(&ext.as_str());
            let metadata = tokio::fs::metadata(&root.real_path).await?;
            let size = if root.is_dir {
                0
            } else {
                i64::try_from(metadata.len())?
            };
            let mime_type = if root.is_dir {
                String::new()
            } else {
                plain_libs::utils::mime::mime_from_ext(&root.real_path).into()
            };
            entries.push(SharedFile {
                name,
                relative_path: root.virtual_path,
                is_dir: root.is_dir,
                size: Long(size),
                mime_type,
                has_thumb,
                created_at: metadata.created().ok().map(|time| Instant(time.into())),
                updated_at: Instant(metadata.modified()?.into()),
            });
        }
        Ok(SharedInfo {
            name: share.name,
            read_only: share.read_only,
            requires_password: !share.password.is_empty(),
            expires_at: share
                .expires_at
                .as_deref()
                .map(crate::graphql::types::parse_instant)
                .transpose()?,
            url_token: share.url_token,
            entries,
        })
    }
}
