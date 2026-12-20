#[cfg(all(feature = "http-runtime", any(target_os = "ios", all(test, target_os = "macos"))))]
pub(crate) mod ios_listener;

#[cfg(feature = "http-client")]
pub mod http_client;

#[cfg(feature = "https")]
pub mod https;
pub mod mdns;
#[cfg(feature = "http-runtime")]
pub mod network;

#[cfg(feature = "websocket")]
pub mod websocket;

#[cfg(feature = "multipart")]
pub mod multipart;
