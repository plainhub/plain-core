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
