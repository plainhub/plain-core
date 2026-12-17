#[cfg(feature = "http_transport")]
pub mod listeners;

#[cfg(feature = "core")]
pub(crate) mod router;

#[cfg(feature = "core")]
pub(crate) mod health;

#[cfg(feature = "core")]
pub(crate) mod fs;

#[cfg(feature = "core")]
pub(crate) mod zip;

#[cfg(feature = "core")]
pub(crate) mod upload;

#[cfg(feature = "core")]
pub(crate) mod managed_proxy;

#[cfg(feature = "core")]
pub(crate) mod graphql;

#[cfg(feature = "core")]
pub(crate) mod init;

#[cfg(feature = "core")]
pub(crate) mod nearby;

#[cfg(feature = "core")]
pub(crate) mod static_files;

#[cfg(feature = "core")]
pub(crate) mod file_response;

#[cfg(feature = "core")]
pub mod web_bundle;

#[cfg(feature = "core")]
pub(crate) mod dlna;

#[cfg(feature = "core")]
pub(crate) mod ble;

pub mod auth;
pub mod websocket;

#[derive(Clone)]
pub(crate) struct ConnectionScheme(pub(crate) &'static str);

#[cfg(feature = "core")]
pub(crate) mod client_connections;

#[cfg(feature = "core")]
fn access_failure(
    status: plain_libs::axum::http::StatusCode,
    code: plain_rs::features::access_error::AccessErrorCode,
) -> plain_libs::axum::response::Response {
    use plain_libs::axum::response::IntoResponse;
    (status, plain_libs::axum::Json(plain_libs::serde_json::json!({ "code": code }))).into_response()
}

#[cfg(all(feature = "core", feature = "http_transport"))]
pub mod accessory;
