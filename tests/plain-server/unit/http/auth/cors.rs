use super::*;
use plain_libs::axum::{Router, body::Body, routing::post};
use plain_libs::tower::ServiceExt;

async fn preflight(
    core: &crate::server::ContentServer,
    origin: &str,
    scheme: &'static str,
) -> Response {
    let router = Router::new()
        .route("/graphql", post(|| async { StatusCode::NO_CONTENT }))
        .layer(plain_libs::axum::middleware::from_fn_with_state(
            core.runtime_state(),
            apply,
        ));
    let mut request = plain_libs::axum::http::Request::builder()
        .method("OPTIONS")
        .uri("/graphql")
        .header("host", "device.local")
        .header("origin", origin)
        .header("access-control-request-method", "POST")
        .header(
            "access-control-request-headers",
            "C-ID, c-platform,c-version,Authorization, Content-Type,x-untrusted",
        )
        .header("x-forwarded-proto", "https")
        .body(Body::empty())
        .unwrap();
    request
        .extensions_mut()
        .insert(crate::http::ConnectionScheme(scheme));
    router.oneshot(request).await.unwrap()
}

#[tokio::test]
async fn cors_uses_actual_scheme_authority_and_safe_preflight_headers() {
    let directory = plain_libs::temporary::tempdir().unwrap();
    let core = crate::server::ContentServer::open(directory.path()).unwrap();
    core.set_build_debug(false);
    let response = preflight(&core, "https://device.local", "https").await;
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(
        response.headers()[header::ACCESS_CONTROL_ALLOW_ORIGIN],
        "https://device.local"
    );
    assert_eq!(response.headers()[header::VARY], "Origin");
    assert_eq!(
        response.headers()[header::ACCESS_CONTROL_ALLOW_HEADERS],
        "c-id, c-platform, c-version, authorization, content-type"
    );
    assert_eq!(
        preflight(&core, "https://device.local", "http")
            .await
            .status(),
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        preflight(&core, "http://device.local:444", "http")
            .await
            .status(),
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        preflight(&core, "http://device.local:80", "http")
            .await
            .status(),
        StatusCode::OK
    );
    core.stop_core().await;
}

#[tokio::test]
async fn cross_origin_access_requires_allow_any_host_even_in_debug() {
    let directory = plain_libs::temporary::tempdir().unwrap();
    let core = crate::server::ContentServer::open(directory.path()).unwrap();
    for (any_host, debug, allowed) in [
        (false, false, false),
        (true, false, true),
        (false, true, false),
        (true, true, true),
        (false, false, false),
    ] {
        core.preferences()
            .unwrap()
            .set("allow_any_host", any_host)
            .unwrap();
        core.set_build_debug(debug);
        let response = preflight(&core, "http://localhost:4000", "http").await;
        assert_eq!(
            response.status(),
            if allowed {
                StatusCode::OK
            } else {
                StatusCode::FORBIDDEN
            }
        );
        assert_eq!(
            response
                .headers()
                .contains_key(header::ACCESS_CONTROL_ALLOW_ORIGIN),
            allowed
        );
    }
    core.stop_core().await;
}

#[tokio::test]
async fn http2_same_origin_uses_uri_authority_without_host_header() {
    let directory = plain_libs::temporary::tempdir().unwrap();
    let core = crate::server::ContentServer::open(directory.path()).unwrap();
    core.set_build_debug(false);
    let router = Router::new()
        .route(
            "/assets/main.js",
            plain_libs::axum::routing::get(|| async { StatusCode::NO_CONTENT }),
        )
        .layer(plain_libs::axum::middleware::from_fn_with_state(
            core.runtime_state(),
            apply,
        ));
    for (origin, expected) in [
        ("https://device.local:8443", StatusCode::NO_CONTENT),
        ("https://device.local", StatusCode::FORBIDDEN),
        ("http://device.local:8443", StatusCode::FORBIDDEN),
        ("https://other.example:8443", StatusCode::FORBIDDEN),
    ] {
        let mut request = plain_libs::axum::http::Request::builder()
            .version(plain_libs::axum::http::Version::HTTP_2)
            .uri("https://device.local:8443/assets/main.js")
            .header(header::ORIGIN, origin)
            .body(Body::empty())
            .unwrap();
        request
            .extensions_mut()
            .insert(crate::http::ConnectionScheme("https"));
        let response = router.clone().oneshot(request).await.unwrap();
        assert_eq!(response.status(), expected, "{origin}");
        assert_eq!(
            response
                .headers()
                .contains_key(header::ACCESS_CONTROL_ALLOW_ORIGIN),
            expected == StatusCode::NO_CONTENT
        );
    }
    core.stop_core().await;
}

async fn host_status(core: &crate::server::ContentServer, host: Option<&str>) -> StatusCode {
    let router = crate::http::router::build_router(
        core.runtime_state(),
        tokio::sync::watch::channel(false).1,
    );
    let mut builder = plain_libs::axum::http::Request::builder()
        .method("GET")
        .uri("/health");
    if let Some(host) = host {
        builder = builder.header("host", host);
    }
    router
        .oneshot(builder.body(Body::empty()).unwrap())
        .await
        .unwrap()
        .status()
}

#[tokio::test]
async fn host_header_validation_checks_local_names_and_addresses() {
    let directory = plain_libs::temporary::tempdir().unwrap();
    let core = crate::server::ContentServer::open(directory.path()).unwrap();
    let state = core.runtime_state();
    let mdns = state
        .prefs
        .get::<String>(plain_rs::features::prefs::pref_keys::MDNS_HOSTNAME)
        .unwrap()
        .unwrap_or_default();
    for host in [
        None,
        Some("localhost"),
        Some("localhost:8080"),
        Some("127.0.0.1:8443"),
        Some("[::1]:8443"),
        Some("device.local"),
        Some("plainapp-usb"),
        Some("plain-aware-peer"),
    ] {
        let status = host_status(&core, host).await;
        assert_ne!(status, StatusCode::MISDIRECTED_REQUEST, "{host:?} should pass");
    }
    if !mdns.is_empty() {
        assert_ne!(
            host_status(&core, Some(&mdns)).await,
            StatusCode::MISDIRECTED_REQUEST,
            "configured mDNS hostname should pass"
        );
    }
    if let Some(local) = plain_libs::utils::ifaddr::list()
        .into_iter()
        .map(|iface| iface.ip)
        .find(|ip| !ip.is_loopback())
    {
        assert_ne!(
            host_status(&core, Some(&format!("{local}:8443"))).await,
            StatusCode::MISDIRECTED_REQUEST,
            "local interface IP should pass"
        );
    }
    for host in [
        "attacker.example",
        "rebind.attacker.example:8443",
        "192.0.2.10",
        "[2001:db8::1]:8443",
    ] {
        assert_eq!(
            host_status(&core, Some(host)).await,
            StatusCode::MISDIRECTED_REQUEST,
            "{host} should be rejected"
        );
    }
    core.stop_core().await;
}

#[tokio::test]
async fn proxy_hostname_does_not_grant_cross_origin_access() {
    if std::env::var("PLAIN_ALLOWED_HOSTS").as_deref() != Ok("one.example, Proxy.Example.") {
        let status = std::process::Command::new(std::env::current_exe().unwrap())
            .arg("proxy_hostname_does_not_grant_cross_origin_access")
            .env("PLAIN_ALLOWED_HOSTS", "one.example, Proxy.Example.")
            .status().unwrap();
        assert!(status.success());
        return;
    }
    let directory = plain_libs::temporary::tempdir().unwrap();
    let core = crate::server::ContentServer::open(directory.path()).unwrap();
    for host in ["proxy.example:8443", "one.example"] {
        assert_ne!(host_status(&core, Some(host)).await, StatusCode::MISDIRECTED_REQUEST);
    }
    assert_eq!(host_status(&core, Some("sub.proxy.example")).await, StatusCode::MISDIRECTED_REQUEST);
    assert_eq!(preflight(&core, "https://proxy.example", "https").await.status(), StatusCode::FORBIDDEN);
    core.runtime_state().prefs.set("allow_any_host", true).unwrap();
    assert_eq!(host_status(&core, Some("unknown.example")).await, StatusCode::MISDIRECTED_REQUEST);
    core.stop_core().await;
}

#[cfg(feature = "http_transport")]
#[tokio::test]
async fn https_hosts_follow_the_active_leaf_without_granting_cross_origin_access() {
    let directory = plain_libs::temporary::tempdir().unwrap();
    let core = crate::server::ContentServer::open(directory.path()).unwrap();
    let (mut cert, key) = plain_libs::tls::generate_pem(&[
        "localhost".into(),
        "phone.example.test".into(),
        "*.devices.example.test".into(),
        "192.0.2.10".into(),
    ]).unwrap();
    let (next, next_key) = plain_libs::tls::generate_pem(&[
        "localhost".into(),
        "new.example.test".into(),
    ]).unwrap();
    let client = http_client::builder()
        .no_proxy()
        .add_root_certificate(http_client::Certificate::from_pem(&cert).unwrap())
        .add_root_certificate(http_client::Certificate::from_pem(&next).unwrap())
        .build()
        .unwrap();
    cert.extend_from_slice(&next);
    let (http, https) = core.start_public(0, 0, cert, key).await.unwrap();
    let request = |scheme: &str, port: u16, host: &str| {
        client.get(format!("{scheme}://localhost:{port}/health"))
            .header(header::HOST, format!("{host}:{port}"))
    };
    for (host, expected) in [
        ("PHONE.example.test", StatusCode::OK),
        ("one.devices.example.test", StatusCode::OK),
        ("devices.example.test", StatusCode::MISDIRECTED_REQUEST),
        ("a.b.devices.example.test", StatusCode::MISDIRECTED_REQUEST),
        ("new.example.test", StatusCode::MISDIRECTED_REQUEST),
        ("192.0.2.10", StatusCode::MISDIRECTED_REQUEST),
    ] {
        let response = request("https", https, host).send().await.unwrap();
        assert_eq!(response.status(), expected, "{host}");
    }
    let host = "phone.example.test";
    let response = request("http", http, host).send().await.unwrap();
    assert_eq!(response.status(), StatusCode::MISDIRECTED_REQUEST);
    for (origin, expected) in [
        (host, StatusCode::OK),
        ("one.devices.example.test", StatusCode::FORBIDDEN),
    ] {
        let response = request("https", https, host)
            .header(header::ORIGIN, format!("https://{origin}:{https}"))
            .send().await.unwrap();
        assert_eq!(response.status(), expected, "{origin}");
    }
    core.stop_public().await;
    let (_, https) = core.start_public(0, 0, next, next_key).await.unwrap();
    for (host, expected) in [
        (host, StatusCode::MISDIRECTED_REQUEST),
        ("new.example.test", StatusCode::OK),
    ] {
        let response = request("https", https, host).send().await.unwrap();
        assert_eq!(response.status(), expected, "{host}");
    }
    core.stop_core().await;
}

#[tokio::test]
async fn tailscale_magicdns_hosts_require_explicit_opt_in() {
    let directory = plain_libs::temporary::tempdir().unwrap();
    let core = crate::server::ContentServer::open(directory.path()).unwrap();
    let state = core.runtime_state();
    for (enabled, expected) in [(false, false), (true, true)] {
        state
            .prefs
            .set(plain_rs::features::prefs::pref_keys::TAILSCALE_ENABLED, enabled)
            .unwrap();
        assert_eq!(host_allowed(&state, "tablet.tail1234.ts.net:8443", None), expected);
        assert_eq!(host_allowed(&state, "TABLET.TAIL1234.TS.NET", None), expected);
        // Bare suffix and lookalike domains must never be accepted.
        assert!(!host_allowed(&state, "ts.net", None));
        assert!(!host_allowed(&state, "evil-ts.net", None));
        assert!(!host_allowed(&state, "tablet.ts.net.evil.test", None));
    }
    core.stop_core().await;
}
