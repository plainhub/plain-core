use super::*;

#[test]
fn accepts_http_hosts_and_rejects_credentials_and_other_schemes() {
    for value in [
        "https://example.com/feed.xml",
        "http://localhost/",
        "http://127.0.0.1/",
        "http://[::1]/",
        "https://198.19.0.1/",
        "http://[fd00::1]/",
    ] {
        assert!(validate_url(&http_client::Url::parse(value).unwrap()).is_ok());
    }
    for value in ["file:///feed", "ftp://example.org/", "https://user:pass@localhost/"] {
        assert!(validate_url(&http_client::Url::parse(value).unwrap()).is_err());
    }
}

#[tokio::test]
async fn feed_uses_system_addresses_for_localhost() {
    let mut addresses = tokio::net::lookup_host(("localhost", 0)).await.unwrap();
    let first = addresses.next().unwrap();
    let endpoint = addresses
        .find(|address| address.is_ipv4() != first.is_ipv4())
        .unwrap_or(first);
    let listener = tokio::net::TcpListener::bind(endpoint).await.unwrap();
    let url = format!(
        "http://localhost:{}/",
        listener.local_addr().unwrap().port()
    );
    let server = plain_libs::axum::Router::new()
        .route("/", plain_libs::axum::routing::get(|| async { "feed" }));
    let task =
        tokio::spawn(async move { plain_libs::axum::serve(listener, server).await.unwrap() });
    let result = crate::features::services::feeds::fetch_text(&url, 64).await;
    task.abort();
    assert_eq!(result.unwrap(), "feed");
}

#[tokio::test]
async fn bookmark_follows_redirect_to_another_local_origin() {
    use plain_libs::axum::{Router, response::Redirect, routing::get};
    let other = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let target = format!("http://{}/", other.local_addr().unwrap());
    let server = Router::new().route("/", get(|| async { "<title>Other</title>" }));
    let second = tokio::spawn(async move { plain_libs::axum::serve(other, server).await.unwrap() });
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}/", listener.local_addr().unwrap());
    let redirect = Router::new().route(
        "/",
        get(move || async move { Redirect::temporary(&target) }),
    );
    let first =
        tokio::spawn(async move { plain_libs::axum::serve(listener, redirect).await.unwrap() });
    let result = crate::features::services::bookmarks::fetch_page_metadata(&url).await;
    first.abort();
    second.abort();
    assert_eq!(result.unwrap().title.as_deref(), Some("Other"));
}
