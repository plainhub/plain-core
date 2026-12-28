use super::*;
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};

async fn serve(
    body: String,
    status: u16,
    declared_length: Option<usize>,
) -> (String, tokio::task::JoinHandle<()>) {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}/rss", listener.local_addr().unwrap());
    let task = tokio::spawn(async move {
        let (mut stream, _) = listener.accept().await.unwrap();
        let mut request = [0; 2048];
        stream.read(&mut request).await.unwrap();
        let length = declared_length
            .map(|n| format!("Content-Length: {n}\r\n"))
            .unwrap_or_default();
        let response =
            format!("HTTP/1.1 {status} Fixture\r\n{length}Connection: close\r\n\r\n{body}");
        let _ = stream.write_all(response.as_bytes()).await;
    });
    (url, task)
}

#[tokio::test]
async fn rss_and_atom_preview_preserve_title_semantics_without_persistence() {
    let db = Db::open(std::path::Path::new(":memory:")).unwrap();
    for (body, expected) in [
        (
            include_str!(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/../plain-rs/testdata/feeds/preview-rss.xml"
            )),
            "A & x &amp; y &#8217; B",
        ),
        (
            include_str!(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/../plain-rs/testdata/feeds/preview-atom.xml"
            )),
            "Atom preview ’",
        ),
    ] {
        let (url, server) = serve(body.into(), 200, Some(body.len())).await;
        assert_eq!(title(&db, &url).await.unwrap(), expected);
        tokio::time::timeout(std::time::Duration::from_secs(5), server)
            .await
            .unwrap()
            .unwrap();
        assert!(db.feeds_list().unwrap().is_empty());
        assert_eq!(db.feed_entry_count("").unwrap(), 0);
    }
}

#[tokio::test]
async fn duplicate_and_invalid_urls_are_rejected_before_network_io() {
    let db = Db::open(std::path::Path::new(":memory:")).unwrap();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}/existing", listener.local_addr().unwrap());
    db.feed_save(
        "existing",
        "Kept",
        &url,
        false,
        &crate::features::feeds::now(),
    )
    .unwrap();
    tokio::select! {
        result = title(&db, &url) => assert_eq!(result.unwrap_err().to_string(), FeedOperationErrorCode::FeedAlreadyExists.as_str()),
        _ = listener.accept() => panic!("Duplicate preview must not fetch"),
    }
    for url in ["", " ", "file:///fixture/feed", "ftp://example.org/feed"] {
        assert!(
            title(&db, url)
                .await
                .unwrap_err()
                .to_string()
                .contains("INVALID_FEED_URL")
        );
    }
    assert_eq!(db.feeds_list().unwrap().len(), 1);
}

#[tokio::test]
async fn http_parse_and_size_failures_do_not_create_feeds() {
    let db = Db::open(std::path::Path::new(":memory:")).unwrap();
    for (body, status, length, expected) in [
        ("unavailable".to_owned(), 503, Some(11), "server:503"),
        (
            "<html>not a feed</html>".to_owned(),
            200,
            None,
            "invalid_feed_content",
        ),
        (
            String::new(),
            200,
            Some(4 * 1024 * 1024 + 1),
            "response_too_large",
        ),
        (
            "x".repeat(4 * 1024 * 1024 + 1),
            200,
            None,
            "response_too_large",
        ),
    ] {
        let (url, server) = serve(body, status, length).await;
        assert!(
            title(&db, &url)
                .await
                .unwrap_err()
                .to_string()
                .to_lowercase()
                .contains(expected),
            "{expected}"
        );
        tokio::time::timeout(std::time::Duration::from_secs(5), server)
            .await
            .unwrap()
            .unwrap();
        assert!(db.feeds_list().unwrap().is_empty());
    }
}

#[tokio::test]
async fn create_feed_identifies_the_client_to_publishers_that_require_a_user_agent() {
    let db = Db::open(std::path::Path::new(":memory:")).unwrap();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}/rss", listener.local_addr().unwrap());
    let server = tokio::spawn(async move {
        let (mut stream, _) = listener.accept().await.unwrap();
        let mut headers = BufReader::new(&mut stream).lines();
        let mut identified = false;
        while let Some(line) = headers.next_line().await.unwrap() {
            if line.is_empty() {
                break;
            }
            identified |= line.split_once(':').is_some_and(|(name, value)| {
                name.eq_ignore_ascii_case("User-Agent") && !value.trim().is_empty()
            });
        }
        let response = if identified {
            let body = "<rss><channel><title>Fixture RSS</title></channel></rss>";
            format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/rss+xml\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            )
        } else {
            "HTTP/1.1 204 No Content\r\nConnection: close\r\n\r\n".into()
        };
        stream.write_all(response.as_bytes()).await.unwrap();
    });
    let feed = super::super::create_without_sync(&db, &url, false, Some("Catalog name"))
        .await
        .unwrap();
    assert_eq!(feed.name, "Catalog name");
    assert_eq!(db.feed_get_by_url(&url).unwrap().unwrap().id, feed.id);
    server.await.unwrap();
}

#[tokio::test]
async fn creation_uses_a_custom_name_and_concurrent_duplicates_stay_unique() {
    let db = Db::open(std::path::Path::new(":memory:")).unwrap();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}/rss", listener.local_addr().unwrap());
    let server = tokio::spawn(async move {
        for _ in 0..2 {
            let (mut stream, _) = listener.accept().await.unwrap();
            let mut request = [0; 2048];
            stream.read(&mut request).await.unwrap();
            let body = "<rss><channel><title>Original title</title></channel></rss>";
            stream
                .write_all(
                    format!(
                        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                        body.len()
                    )
                    .as_bytes(),
                )
                .await
                .unwrap();
        }
    });
    let (first, second) = tokio::join!(
        super::super::create_without_sync(&db, &url, false, Some("First custom")),
        super::super::create_without_sync(&db, &url, false, Some("Second custom")),
    );
    assert_ne!(first.is_ok(), second.is_ok());
    let (created, rejected) = match (first, second) {
        (Ok(created), Err(error)) | (Err(error), Ok(created)) => (created, error),
        _ => panic!("Exactly one creation must succeed"),
    };
    assert!(matches!(
        created.name.as_str(),
        "First custom" | "Second custom"
    ));
    assert_eq!(rejected.to_string(), FeedOperationErrorCode::FeedAlreadyExists.as_str());
    assert_eq!(db.feeds_list().unwrap().len(), 1);
    tokio::time::timeout(std::time::Duration::from_secs(5), server)
        .await
        .unwrap()
        .unwrap();
}

#[test]
fn migrated_character_data_fixtures_preserve_entry_titles_links_and_descriptions() {
    let db = Db::open(std::path::Path::new(":memory:")).unwrap();
    let feed = db
        .feed_save(
            "fixture",
            "Fixture",
            "https://example.org/rss",
            false,
            &crate::features::feeds::now(),
        )
        .unwrap();
    let rss = include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../plain-rs/testdata/feeds/preview-rss.xml"
    ));
    let parsed = super::super::parse_feed(rss).unwrap();
    let rows: Vec<_> = parsed
        .entries
        .into_iter()
        .map(|entry| super::super::item_to_row(&feed, entry))
        .collect();
    assert_eq!(rows.len(), 2);
    assert_eq!(
        (&*rows[0].title, &*rows[0].url, &*rows[0].description),
        ("示例标题", "https://example.org/one", "hello")
    );
    assert_eq!(
        (&*rows[1].title, &*rows[1].url),
        ("Second ’ title", "https://example.org/two")
    );
}

#[tokio::test]
#[ignore = "requires a feed hostname resolved through a Fake-IP VPN"]
async fn create_feed_through_vpn_dns() {
    let url = std::env::var("PLAIN_TEST_FEED_URL").unwrap();
    let target = plain_libs::protocols::http_client::Url::parse(&url).unwrap();
    let host = target.domain().unwrap();
    assert!(tokio::net::lookup_host((host, 443)).await.unwrap().any(|addr| {
        matches!(addr.ip(), std::net::IpAddr::V4(ip) if matches!(ip.octets(), [198, 18 | 19, _, _]))
    }));
    let db = Db::open(std::path::Path::new(":memory:")).unwrap();
    let feed = crate::features::services::feeds::create_without_sync(&db, &url, false, None)
        .await
        .unwrap();
    assert_eq!(db.feed_get_by_url(&url).unwrap().unwrap().id, feed.id);
}
