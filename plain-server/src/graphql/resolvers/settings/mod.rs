//! Public preference roots share the local Rust store and notify UI projections.

pub mod mutation;
pub mod state;

pub mod query;

use plain_graphql::Context;
use plain_rs::features::prefs::Prefs;
use plain_rs::features::prefs::pref_keys::{
    DESKTOP_DOWNLOAD_DIRS, HARDWARE_SHARING_DEVICES, HTTP_SERVER_ENABLED, MDNS_HOSTNAME,
};
use std::sync::Arc;

fn prefs<'a>(ctx: &'a Context<'_>) -> &'a Arc<Prefs> {
    ctx.data_unchecked::<Arc<Prefs>>()
}

#[cfg(test)]
#[path = "../../../../../tests/plain-server/unit/graphql/resolvers/settings/mod.rs"]
mod tests;

fn local_only_in_developer_mode(key: &str) -> bool {
    matches!(key, DESKTOP_DOWNLOAD_DIRS | HARDWARE_SHARING_DEVICES | HTTP_SERVER_ENABLED | MDNS_HOSTNAME)
}

fn is_local(ctx: &Context<'_>) -> bool {
    ctx.data_opt::<crate::graphql::executor::RequestOrigin>()
        == Some(&crate::graphql::executor::RequestOrigin::Local)
}

pub(crate) fn authorize(ctx: &Context<'_>, key: &str) -> plain_graphql::Result<()> {
    if !plain_rs::features::prefs::pref_keys::writable(key, is_local(ctx)) {
        return Err(plain_graphql::Error::new("Preference is not accessible"));
    }
    Ok(())
}
