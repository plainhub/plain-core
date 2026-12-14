#[cfg(feature = "core")]
pub(crate) mod auth;

#[cfg(feature = "core")]
pub(crate) mod screen;

#[cfg(feature = "core")]
pub(crate) mod image_editor;

#[cfg(feature = "core")]
pub(crate) mod status;

#[cfg(feature = "core")]
pub(crate) mod runtime;

#[cfg(feature = "core")]
pub(crate) mod graphql;

#[cfg(feature = "core")]
pub(crate) mod hardware;

#[cfg(feature = "core")]
#[derive(Clone)]
pub(crate) struct PublicState {
    pub(crate) state: crate::server::ServerState,
    pub(crate) stop: tokio::sync::watch::Receiver<bool>,
}
