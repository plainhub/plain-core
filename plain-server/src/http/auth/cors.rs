use plain_libs::protocols::http_client;
use crate::{http::{ConnectionScheme, access_failure}, server::ServerState};
use plain_rs::features::access_error::AccessErrorCode;
use plain_rs::infrastructure::tls_identity::ServerCertificate;
use std::sync::Arc;
use plain_libs::axum::{
    extract::{Request, State},
    http::{Method, StatusCode, header},
    middleware::Next,
    response::{IntoResponse, Response},
};

fn is_potentially_trustworthy(scheme: &str, host: &str) -> bool {
    if scheme == "https" {
        return true;
    }
    let Ok(url) = http_client::Url::parse(&format!("{scheme}://{host}")) else {
        return false;
    };
    let Some(host) = url.host_str() else {
        return false;
    };
    let host = host.strip_suffix('.').unwrap_or(host);
    host == "localhost"
        || host.ends_with(".localhost")
        || host
            .trim_start_matches('[')
            .trim_end_matches(']')
            .parse::<std::net::IpAddr>()
            .is_ok_and(|ip| ip.is_loopback())
}

fn request_authority(request: &Request) -> Option<&str> {
    request
        .uri()
        .authority()
        .map(|authority| authority.as_str())
        .or_else(|| request.headers().get(header::HOST).and_then(|host| host.to_str().ok()))
}

fn same_origin(request: &Request, scheme: &str) -> bool {
    request.headers().get(header::ORIGIN).is_none_or(|origin| {
        let origin = origin.to_str().ok().and_then(|value| http_client::Url::parse(value).ok());
        let expected = request_authority(request)
            .and_then(|host| http_client::Url::parse(&format!("{scheme}://{host}")).ok());
        origin.zip(expected).is_some_and(|(origin, expected)| {
            origin.scheme() == expected.scheme() && origin.origin() == expected.origin()
        })
    })
}

pub(crate) fn native_loopback(state: &ServerState, request: &Request) -> bool {
    use plain_libs::axum::extract::ConnectInfo;
    use std::net::SocketAddr;
    request
        .extensions()
        .get::<ConnectInfo<SocketAddr>>()
        .is_some_and(|peer| peer.0.ip().is_loopback())
        && request
            .extensions()
            .get::<ConnectionScheme>()
            .is_some_and(|scheme| scheme.0 == "http")
        && request_authority(request)
            .and_then(|host| host.parse::<plain_libs::axum::http::uri::Authority>().ok())
            .is_some_and(|authority| {
                matches!(authority.host(), "localhost" | "127.0.0.1" | "[::1]")
            })
        && request.headers().get(header::ORIGIN).is_none_or(|origin| {
            matches!(
                origin.as_bytes(),
                b"tauri://localhost" | b"http://tauri.localhost" | b"https://tauri.localhost"
            ) || (state.build_debug.load(std::sync::atomic::Ordering::Relaxed)
                && origin.as_bytes() == b"http://localhost:4000")
        })
}

/// Host header used by the USB accessory transport.
const USB_HOST: &str = "plainapp-usb";
/// Host header used by the peer-aware transport (`peer_sdk::aware_request`).
const AWARE_PEER_HOST: &str = "plain-aware-peer";

fn host_allowed(state: &ServerState, authority: &str, certificate: Option<&ServerCertificate>) -> bool {
    let Ok(parsed) = http_client::Url::parse(&format!("http://{authority}")) else {
        return false;
    };
    let Some(host) = parsed.host_str() else {
        return false;
    };
    let host = host.trim_end_matches('.').to_ascii_lowercase();
    if host.is_empty() {
        return false;
    }
    if host == "localhost" || host.ends_with(".localhost") || host == USB_HOST || host == AWARE_PEER_HOST {
        return true;
    }
    if host.ends_with(".local")
        || (host.ends_with(".ts.net")
            && state
                .prefs
                .get_or(plain_rs::features::prefs::pref_keys::TAILSCALE_ENABLED, false))
        || state.allowed_hosts.contains(&host)
    {
        return true;
    }
    if let Ok(Some(configured)) = state
        .prefs
        .get::<String>(plain_rs::features::prefs::pref_keys::MDNS_HOSTNAME)
    {
        let configured = configured.trim().trim_end_matches('.').to_ascii_lowercase();
        if !configured.is_empty() && (host == configured || host == format!("{configured}.local")) {
            return true;
        }
    }
    let literal = host.trim_start_matches('[').trim_end_matches(']');
    let literal = literal.split('%').next().unwrap_or(literal);
    if let Ok(ip) = literal.parse::<std::net::IpAddr>() {
        let ip = ip.to_canonical();
        if ip.is_loopback() {
            return true;
        }
        let text = ip.to_string();
        return match ip {
            std::net::IpAddr::V4(_) => {
                plain_libs::utils::ifaddr::list()
                    .iter()
                    .any(|iface| iface.ip == ip)
                    || plain_rs::infrastructure::protocols::mdns::host_responder::local_ipv4_strs()
                        .contains(&text)
            }
            std::net::IpAddr::V6(_) => {
                plain_rs::infrastructure::protocols::mdns::host_responder::is_local_ipv6(&text)
                    || plain_libs::utils::ifaddr::list_v6()
                        .iter()
                        .any(|iface| iface.ip.to_canonical() == ip)
            }
        };
    }
    certificate.is_some_and(|cert| cert.matches_dns_name(&host))
}

pub(crate) async fn apply(
    State(state): State<ServerState>,
    request: Request,
    next: Next,
) -> Response {
    let scheme = request
        .extensions()
        .get::<ConnectionScheme>()
        .map_or("http", |scheme| scheme.0);
    let certificate = if scheme == "https" {
        request.extensions().get::<Arc<ServerCertificate>>().map(Arc::as_ref)
    } else {
        None
    };
    if let Some(authority) = request_authority(&request)
        && !host_allowed(&state, authority, certificate)
    {
        return access_failure(StatusCode::MISDIRECTED_REQUEST, AccessErrorCode::OriginMismatch);
    }
    let trustworthy = is_potentially_trustworthy(scheme, request_authority(&request).unwrap_or_default());
    let origin = request.headers().get(header::ORIGIN).cloned();
    let native_proxy = (request.uri().path() == "/fs" || request.uri().path().starts_with("/proxy/"))
        && native_loopback(&state, &request);
    let mut allow_headers = None;
    if origin.is_some() {
        if !same_origin(&request, scheme)
            && !native_proxy
            && !state.prefs.get_or("allow_any_host", false)
        {
            return access_failure(StatusCode::FORBIDDEN, AccessErrorCode::OriginMismatch);
        }
        allow_headers = request
            .headers()
            .get(header::ACCESS_CONTROL_REQUEST_HEADERS)
            .and_then(|v| v.to_str().ok())
            .map(|value| {
                value
                    .split(',')
                    .map(|value| value.trim().to_ascii_lowercase())
                    .filter(|value| {
                        matches!(value.as_str(), "content-type" | "authorization" | "accept")
                            || value.starts_with("c-")
                            || (native_proxy && matches!(value.as_str(), "range" | "if-range" | "if-none-match" | "if-modified-since"))
                    })
                    .collect::<Vec<_>>()
                    .join(", ")
            });
    }
    let options = origin.is_some() && request.method() == Method::OPTIONS;
    let mut response = if options {
        StatusCode::OK.into_response()
    } else {
        next.run(request).await
    };
    let headers = response.headers_mut();
    headers.insert(
        "x-server-time",
        plain_libs::utils::dbtime::now_millis_or_zero()
            .to_string()
            .parse()
            .unwrap(),
    );
    if trustworthy {
        headers.insert("cross-origin-opener-policy", "same-origin".parse().unwrap());
        headers.insert(
            "cross-origin-embedder-policy",
            "credentialless".parse().unwrap(),
        );
    }
    if let Some(origin) = origin {
        headers.insert(header::ACCESS_CONTROL_ALLOW_ORIGIN, origin);
        headers.append(header::VARY, "Origin".parse().unwrap());
        if native_proxy {
            headers.insert(
                header::ACCESS_CONTROL_EXPOSE_HEADERS,
                plain_libs::axum::http::HeaderValue::from_static("content-disposition, content-range, etag"),
            );
        }
        if options {
            headers.insert(
                header::ACCESS_CONTROL_ALLOW_METHODS,
                "GET, POST, PUT, PATCH, DELETE, OPTIONS, HEAD".parse().unwrap(),
            );
            headers.insert(header::ACCESS_CONTROL_MAX_AGE, "86400".parse().unwrap());
            if let Some(value) = allow_headers.filter(|v| !v.is_empty()) {
                if let Ok(value) = value.parse() {
                    headers.insert(header::ACCESS_CONTROL_ALLOW_HEADERS, value);
                }
            }
        }
    }
    response
}

#[cfg(test)]
#[path = "../../../../tests/plain-server/unit/http/auth/cors.rs"]
mod tests;
