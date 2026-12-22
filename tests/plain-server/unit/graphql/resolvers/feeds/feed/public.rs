use crate::test_support::schema::SchemaFixture as PublicSchema;
use plain_graphql::Request;
use plain_rs::features::prefs::Prefs;
use plain_rs::infrastructure::db::Db;
use plain_rs::infrastructure::db::notes_feeds::FeedEntryRow;
use plain_rs::infrastructure::host::bridge::Host;
use plain_libs::serde_json::{Value, json};
use std::sync::Arc;

fn stub(host: Arc<Host>, handler: impl Fn(&str, Value) -> Value + Send + 'static) {
    let (generation, mut requests) = host.connect();
    let host = host.clone();
    tokio::spawn(async move {
        while let Some(request) = requests.recv().await {
            let Some(id) = request["id"].as_u64() else {
                continue;
            };
            let result = handler(
                &request["method"].as_str().unwrap_or_default(),
                request["params"].clone(),
            );
            let _ = host.reply(generation, json!({ "id": id, "result": result }));
        }
    });
}

fn fixture() -> (plain_libs::temporary::TempDir, PublicSchema) {
    fixture_with(|method, _| panic!("unexpected host call {method}"))
}

fn fixture_with(
    handler: impl Fn(&str, Value) -> Value + Send + 'static,
) -> (plain_libs::temporary::TempDir, PublicSchema) {
    let dir = plain_libs::temporary::tempdir().unwrap();
    let prefs = Arc::new(Prefs::load(&dir.path().join("prefs.json")).unwrap());
    let db = Arc::new(Db::open(&dir.path().join("data.db")).unwrap());
    let host = Arc::new(Host::default());
    stub(host.clone(), handler);
    let directory = dir.path().to_path_buf();
    let (events, _) = tokio::sync::broadcast::channel(16);
    (
        dir,
        crate::test_support::schema::build(host, events, prefs, db, directory),
    )
}

fn database(schema: &PublicSchema) -> &Arc<Db> {
    schema.data::<Arc<Db>>().unwrap()
}

async fn query(schema: &PublicSchema, document: &str) -> Value {
    plain_libs::serde_json::to_value(schema.execute(document).await).unwrap()
}

const NOW: &str = "2026-01-02T03:04:05+00:00";

fn seed_feed(db: &Arc<Db>, id: &str, name: &str) {
    db.feed_save(
        id,
        name,
        &format!("https://example.com/{id}.xml"),
        false,
        NOW,
    )
    .unwrap();
}

fn seed_entry(db: &Arc<Db>, feed: &str, title: &str, image: &str) {
    db.feed_entries_insert(&[FeedEntryRow {
        id: format!("entry-{title}"),
        feed_id: feed.to_string(),
        title: title.to_string(),
        url: format!("https://example.com/{title}"),
        image: image.to_string(),
        description: String::new(),
        author: String::new(),
        content: String::new(),
        source_entry_id: format!("raw-{title}"),
        published_at: NOW.to_string(),
        is_read: false,
        created_at: NOW.to_string(),
        updated_at: NOW.to_string(),
    }])
    .unwrap();
}

#[tokio::test]
async fn an_unknown_feed_is_null_rather_than_an_error() {
    let (_dir, schema) = fixture();
    let data = query(&schema, r#"query { feed(id: "nope") { name } }"#).await;
    assert!(
        data["errors"].as_array().is_none_or(Vec::is_empty),
        "{data}"
    );
    assert!(data["data"]["feed"].is_null(), "{data}");
}

#[tokio::test]
async fn feeds_are_listed_with_the_fields_the_contract_promises() {
    let (_dir, schema) = fixture();
    let db = database(&schema);
    seed_feed(db, "one", "Daily news");
    let listed = query(
        &schema,
        r#"query { feeds { id name url fetchContent logo lastSyncAt lastError { code detail } createdAt } }"#,
    )
    .await;
    let rows = listed["data"]["feeds"].as_array().unwrap();
    assert_eq!(rows.len(), 1, "{listed}");
    assert_eq!(rows[0]["name"], "Daily news");
    assert_eq!(rows[0]["url"], "https://example.com/one.xml");
    assert_eq!(rows[0]["fetchContent"], false);
    assert_eq!(rows[0]["lastError"]["code"], "NONE");
    // `feed_save` never stamps a sync time, so this is the null branch and
    // not a default zero wearing an Instant.
    assert!(rows[0]["lastSyncAt"].is_null(), "{listed}");
}

/// A client's own url token is what turns a stored reference into a URL, so
/// the contract carries the reference itself. The app's feed roots encrypt
/// the value before returning it; if this ever regresses, a non-http
/// reference comes back as an opaque token the client cannot decrypt.
#[tokio::test]
async fn an_entry_image_is_the_stored_reference_not_a_prebaked_token() {
    let (_dir, schema) = fixture();
    let db = database(&schema);
    seed_feed(db, "images", "Images");
    seed_entry(db, "images", "local", "entry-image.png");
    seed_entry(db, "images", "remote", "https://cdn.example.com/a.png");

    let entries = query(
        &schema,
        r#"query { feedEntries(query: "", offset: 0, limit: 10) { title image } }"#,
    )
    .await;
    let rows = entries["data"]["feedEntries"].as_array().unwrap();
    let by_title = |name: &str| {
        rows.iter()
            .find(|row| row["title"] == name)
            .map(|row| row["image"].clone())
            .unwrap()
    };
    assert_eq!(by_title("local"), "entry-image.png", "{entries}");
    assert_eq!(
        by_title("remote"),
        "https://cdn.example.com/a.png",
        "{entries}"
    );
}

#[tokio::test]
async fn entries_carry_their_feed_and_the_contract_entry_counts() {
    let (_dir, schema) = fixture();
    let db = database(&schema);
    seed_feed(db, "counts", "Counts");
    seed_entry(db, "counts", "first", "");
    seed_entry(db, "counts", "second", "");
    seed_entry(db, "counts", "third", "");

    let entries = query(
        &schema,
        r#"query { feedEntries(query: "", offset: 0, limit: 10) {
            id title tags { name } feed { id }
        } }"#,
    )
    .await;
    let list = entries["data"]["feedEntries"].as_array().unwrap();
    assert_eq!(list.len(), 3, "{entries}");
    let first = list
        .iter()
        .find(|row| row["title"] == "first")
        .unwrap_or_else(|| panic!("missing the seeded entry: {entries}"));
    let removed = schema.execute(r#"{feedEntries(query:"",offset:0,limit:1){rawId}}"#).await;
    assert!(removed.errors.iter().any(|e| e.message.contains("rawId") && e.message.contains("FeedEntry")), "{:?}", removed.errors);
    assert_eq!(first["feed"]["id"], "counts");
    assert_eq!(first["tags"].as_array().map(Vec::len), Some(0));

    let counts = query(&schema, r#"query { feedEntryCounts { feedId count } }"#).await;
    let rows = counts["data"]["feedEntryCounts"].as_array().unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0]["feedId"], "counts");
    assert_eq!(rows[0]["count"], 3);

    let total = query(&schema, r#"query { feedEntryCount(query: "") }"#).await;
    assert_eq!(total["data"]["feedEntryCount"], 3);
}

#[tokio::test]
async fn paging_and_the_search_dsl_narrow_the_entry_list() {
    let (_dir, schema) = fixture();
    let db = database(&schema);
    seed_feed(db, "paging", "Paging");
    seed_entry(db, "paging", "alpha", "");
    seed_entry(db, "paging", "beta", "");
    seed_entry(db, "paging", "gamma", "");

    let page = query(
        &schema,
        r#"query { feedEntries(query: "", offset: 0, limit: 2) { title } }"#,
    )
    .await;
    assert_eq!(
        page["data"]["feedEntries"].as_array().map(Vec::len),
        Some(2)
    );

    let filtered = query(
        &schema,
        r#"query { feedEntries(query: "text:beta", offset: 0, limit: 10) { title } }"#,
    )
    .await;
    let rows = filtered["data"]["feedEntries"].as_array().unwrap();
    assert_eq!(rows.len(), 1, "{filtered}");
    assert_eq!(rows[0]["title"], "beta");
}

/// Same reason as `deleteNotes`: a whole-library delete has to be spelled out.
#[tokio::test]
async fn a_blank_bulk_query_is_refused_before_the_store_is_touched() {
    let (_dir, schema) = fixture();
    let db = database(&schema);
    seed_feed(db, "bulk", "Bulk");
    seed_entry(db, "bulk", "keep", "");

    for filter in crate::test_support::BLANK_QUERY_INPUTS {
        let refused = query(&schema, &format!(
            "mutation {{ deleteFeedEntries(query:{}) {{ affectedCount }} }}", json!(filter)
        )).await;
        assert!(!refused["errors"].as_array().is_none_or(Vec::is_empty), "{refused}");
        let total = query(&schema, r#"query { feedEntryCount(query: "") }"#).await;
        assert_eq!(total["data"]["feedEntryCount"], 1);
    }
}

#[tokio::test]
async fn marking_read_counts_what_it_actually_flipped() {
    let (_dir, schema) = fixture();
    let db = database(&schema);
    seed_feed(db, "read", "Read");
    seed_entry(db, "read", "one", "");
    seed_entry(db, "read", "two", "");

    for filter in crate::test_support::BLANK_QUERY_INPUTS {
        let document = format!("mutation {{ markFeedEntriesRead(query:{},read:true) {{ affectedCount }} }}", json!(filter));
        let refused = query(&schema, &document).await;
        assert!(!refused["errors"].as_array().is_none_or(Vec::is_empty), "{refused}");
        let entries = query(&schema, r#"{ feedEntries(query:"",offset:0,limit:10) { read } }"#).await;
        let rows = entries["data"]["feedEntries"].as_array().unwrap();
        assert_eq!(rows.len(), 2);
        assert!(rows.iter().all(|row| row["read"] == false));
    }

    let marked = query(
        &schema,
        r#"mutation { markFeedEntriesRead(query: "feed_id:read", read: true) { affectedCount } }"#,
    )
    .await;
    assert_eq!(marked["data"]["markFeedEntriesRead"]["affectedCount"], 2);

    let entries = query(
        &schema,
        r#"query { feedEntries(query: "", offset: 0, limit: 10) { read } }"#,
    )
    .await;
    for row in entries["data"]["feedEntries"].as_array().unwrap() {
        assert_eq!(row["read"], true, "{entries}");
    }
}

#[tokio::test]
async fn renaming_a_feed_reports_the_row_it_changed() {
    let (_dir, schema) = fixture();
    seed_feed(database(&schema), "rename", "Old name");
    let updated = query(
        &schema,
        r#"mutation { updateFeed(id: "rename", name: "Daily", fetchContent: true) { name fetchContent } }"#,
    )
    .await;
    assert_eq!(updated["data"]["updateFeed"]["name"], "Daily");
    assert_eq!(updated["data"]["updateFeed"]["fetchContent"], true);
}

#[tokio::test]
async fn changing_a_feed_url_reports_the_new_url() {
    let (_dir, schema) = fixture();
    seed_feed(database(&schema), "moved", "Moved");
    let updated = query(
        &schema,
        r#"mutation { updateFeed(id: "moved", url: "https://other.example/feed.xml") { url } }"#,
    )
    .await;
    assert_eq!(
        updated["data"]["updateFeed"]["url"],
        "https://other.example/feed.xml"
    );
}

#[tokio::test]
async fn deleting_a_feed_takes_its_entries_with_it() {
    let (_dir, schema) = fixture();
    let db = database(&schema);
    seed_feed(db, "gone", "Gone");
    seed_entry(db, "gone", "orphan", "");

    let deleted = query(&schema, r#"mutation { deleteFeed(id: "gone") }"#).await;
    assert_eq!(deleted["data"]["deleteFeed"], true);

    let total = query(&schema, r#"query { feedEntryCount(query: "") }"#).await;
    assert_eq!(total["data"]["feedEntryCount"], 0, "{total}");
}

#[tokio::test]
async fn opml_round_trips_through_export_and_import() {
    let (_dir, schema) = fixture();
    let db = database(&schema);
    seed_feed(db, "round", "Round trip");

    let exported = query(&schema, r#"query { exportFeeds }"#).await;
    let opml = exported["data"]["exportFeeds"]
        .as_str()
        .unwrap()
        .to_string();
    assert!(opml.contains("https://example.com/round.xml"), "{opml}");

    query(&schema, r#"mutation { deleteFeed(id: "round") }"#).await;
    let imported = query(
        &schema,
        &format!(
            "mutation {{ importFeeds(content: {}) }}",
            plain_libs::serde_json::to_string(&opml).unwrap()
        ),
    )
    .await;
    assert!(
        imported["errors"].as_array().is_none_or(Vec::is_empty),
        "{imported}"
    );

    let feeds = query(&schema, r#"query { feeds { url } }"#).await;
    let urls: Vec<&str> = feeds["data"]["feeds"]
        .as_array()
        .unwrap()
        .iter()
        .map(|row| row["url"].as_str().unwrap_or_default())
        .collect();
    assert_eq!(urls, vec!["https://example.com/round.xml"], "{feeds}");
}

#[tokio::test]
async fn graphql_feed_entry_joins_and_counts() {
    let (_dir, schema) = fixture();
    let db = database(&schema).clone();
    let at = plain_libs::utils::dbtime::now_iso();
    db.feed_save("feed", "News", "https://example.org/rss", false, &at)
        .unwrap();
    db.feed_entries_insert(&[FeedEntryRow {
        id: "entry".into(),
        feed_id: "feed".into(),
        title: "Headline".into(),
        url: "https://example.org/article".into(),
        image: String::new(),
        description: "Summary".into(),
        author: String::new(),
        content: String::new(),
        source_entry_id: "hash".into(),
        published_at: at.clone(),
        is_read: false,
        created_at: at.clone(),
        updated_at: at,
    }])
    .unwrap();
    let response = schema.execute(Request::new(r#"{ feedEntry(id: "entry") { title tags { id } feed { name } } feedEntries(offset: 0, limit: 10, query: "feed_id:feed") { id feedId } feedEntryCount(query: "feed_id:feed") feedEntryCounts { feedId count } }"#).data(db)).await;
    assert!(response.errors.is_empty(), "{:?}", response.errors);
    let data = response.data.into_json().unwrap();
    assert_eq!(data["feedEntry"]["feed"]["name"], "News");
    assert_eq!(data["feedEntries"][0]["feedId"], "feed");
    assert_eq!(data["feedEntryCount"], 1);
    assert_eq!(data["feedEntryCounts"][0]["count"], 1);
}

#[tokio::test]
async fn deleting_entries_in_one_main_mutation_cleans_only_the_selected_feed_relations() {
    let (_dir, schema) = fixture();
    let db = database(&schema);
    seed_feed(db, "selected", "Selected");
    seed_feed(db, "other", "Other");
    seed_entry(db, "selected", "remove", "");
    seed_entry(db, "other", "keep", "");
    db.with_conn(|connection| connection.execute_batch("INSERT INTO tags VALUES ('feed-tag','Feed','FEED_ENTRY','2026-01-01','2026-01-01'),('note-tag','Note','NOTE','2026-01-01','2026-01-01'); INSERT INTO tag_relations(tag_id,target_key,created_at) VALUES('feed-tag','entry-remove','2026-01-01'),('feed-tag','entry-keep','2026-01-01'),('note-tag','entry-remove','2026-01-01');")).unwrap();
    let response = query(
        &schema,
        r#"mutation { deleteFeedEntries(query: "feed_id:selected") { affectedCount } }"#,
    )
    .await;
    assert!(
        response["errors"].as_array().is_none_or(Vec::is_empty),
        "{response}"
    );
    assert_eq!(response["data"]["deleteFeedEntries"]["affectedCount"], 1);
    assert_eq!(db.feed_entry_count("all:true").unwrap(), 1);
    let relations: Vec<(String, String)> = db
        .with_conn(|connection| {
            let mut statement = connection.prepare(
                "SELECT tag_id,target_key FROM tag_relations ORDER BY tag_id,target_key",
            )?;
            statement
                .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?
                .collect::<plain_libs::rusqlite::Result<_>>()
        })
        .unwrap();
    assert_eq!(
        relations,
        vec![
            ("feed-tag".into(), "entry-keep".into()),
            ("note-tag".into(), "entry-remove".into())
        ]
    );
    assert_eq!(
        db.with_conn(|connection| connection
            .query_row("SELECT COUNT(*) FROM tags", [], |row| row.get::<_, i64>(0)))
            .unwrap(),
        2
    );
}

#[tokio::test]
async fn preview_and_atomic_patch_use_main_schema_without_host_calls() {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let (_dir, schema) = fixture();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}/preview", listener.local_addr().unwrap());
    let responder = tokio::spawn(async move {
        let (mut stream, _) = listener.accept().await.unwrap();
        let mut request = [0; 2048];
        stream.read(&mut request).await.unwrap();
        let body = "<rss><channel><title>Preview &amp; title</title></channel></rss>";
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
    });
    let response = query(
        &schema,
        &format!("query {{ fetchFeedTitle(url: {}) }}", json!(url)),
    )
    .await;
    assert!(
        response["errors"].as_array().is_none_or(Vec::is_empty),
        "{response}"
    );
    assert_eq!(response["data"]["fetchFeedTitle"], "Preview & title");
    assert!(database(&schema).feeds_list().unwrap().is_empty());
    tokio::time::timeout(std::time::Duration::from_secs(5), responder)
        .await
        .unwrap()
        .unwrap();
    seed_feed(database(&schema), "one", "Original");
    seed_feed(database(&schema), "neighbor", "Neighbor");
    let response = query(&schema, "mutation { updateFeed(id:\"one\",name:\"Renamed\",url:\"https://example.org/changed\",fetchContent:true) { name url fetchContent } }").await;
    assert!(
        response["errors"].as_array().is_none_or(Vec::is_empty),
        "{response}"
    );
    assert_eq!(
        response["data"]["updateFeed"],
        json!({"name":"Renamed","url":"https://example.org/changed","fetchContent":true})
    );
    let response = query(
        &schema,
        "mutation { updateFeed(id:\"one\",fetchContent:false) { name url fetchContent } }",
    )
    .await;
    assert_eq!(
        response["data"]["updateFeed"],
        json!({"name":"Renamed","url":"https://example.org/changed","fetchContent":false})
    );
    let response = query(&schema, "mutation { updateFeed(id:\"one\",name:\"Must not persist\",url:\"https://example.com/neighbor.xml\") { id } }").await;
    assert!(!response["errors"].as_array().unwrap().is_empty());
    let row = database(&schema).feed_get("one").unwrap().unwrap();
    assert_eq!(
        (&*row.name, &*row.url),
        ("Renamed", "https://example.org/changed")
    );
    assert_eq!(
        database(&schema)
            .feed_get("neighbor")
            .unwrap()
            .unwrap()
            .name,
        "Neighbor"
    );
}

#[tokio::test]
async fn feed_error_code_is_a_non_null_named_enum_and_keeps_storage_values() {
    use plain_rs::features::feeds::{FeedError, FeedErrorCode};
    let (_dir, schema) = fixture();
    let response = query(
        &schema,
        r#"{
        field: __type(name: "FeedError") { fields { name type { kind ofType { kind name } } } }
        codes: __type(name: "FeedErrorCode") { kind enumValues { name } }
    }"#,
    )
    .await;
    let fields = response["data"]["field"]["fields"].as_array().unwrap();
    let code = fields.iter().find(|field| field["name"] == "code").unwrap();
    assert_eq!(
        code["type"],
        json!({"kind":"NON_NULL","ofType":{"kind":"ENUM","name":"FeedErrorCode"}})
    );
    assert_eq!(response["data"]["codes"]["kind"], "ENUM");
    let mut names: Vec<_> = response["data"]["codes"]["enumValues"]
        .as_array()
        .unwrap()
        .iter()
        .map(|value| value["name"].as_str().unwrap())
        .collect();
    names.sort_unstable();
    assert_eq!(
        names,
        ["DNS", "NONE", "PARSE", "SERVER", "TIMEOUT", "UNKNOWN"]
    );
    let db = database(&schema);
    seed_feed(db, "typed", "Typed");
    for (code, wire) in [
        (FeedErrorCode::None, "NONE"),
        (FeedErrorCode::Timeout, "TIMEOUT"),
        (FeedErrorCode::Server, "SERVER"),
        (FeedErrorCode::Dns, "DNS"),
        (FeedErrorCode::Parse, "PARSE"),
        (FeedErrorCode::Unknown, "UNKNOWN"),
        (FeedErrorCode::None, "NONE"),
    ] {
        db.feed_set_sync_status(
            "typed",
            NOW,
            &FeedError {
                code,
                detail: "fixture".into(),
            },
        )
        .unwrap();
        let response = query(
            &schema,
            r#"{ feed(id:"typed") { lastError { code detail } } }"#,
        )
        .await;
        assert_eq!(
            response["data"]["feed"]["lastError"],
            json!({"code":wire,"detail":"fixture"})
        );
    }
    db.with_conn(|connection| {
        connection.execute(
            "UPDATE feeds SET last_error=?1 WHERE id='typed'",
            [r#"{"code":"INVALID","detail":"bad"}"#],
        )
    })
    .unwrap();
    let response = query(&schema, r#"{ feed(id:"typed") { lastError { code } } }"#).await;
    assert!(
        !response["errors"].as_array().unwrap().is_empty(),
        "{response}"
    );
}

#[tokio::test]
async fn synchronized_entry_images_use_fid_in_mutation_and_queries() {
    use plain_libs::axum::{Router, routing::get};
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let server = tokio::spawn(async move {
        plain_libs::axum::serve(
            listener,
            Router::new()
                .route(
                    "/article",
                    get(|| async {
                        "<article><p>Generated full article.</p><img src='/image'></article>"
                    }),
                )
                .route(
                    "/image",
                    get(|| async {
                        (
                            [("content-type", "image/png")],
                            b"generated article image".as_slice(),
                        )
                    }),
                ),
        )
        .await
        .unwrap();
    });
    let (directory, schema) = fixture();
    let db = database(&schema);
    seed_feed(db, "images", "Images");
    db.feed_entries_insert(&[FeedEntryRow {
        id: "generated-entry".into(),
        is_read: false,
        feed_id: "images".into(),
        title: "Generated entry".into(),
        url: format!("http://{address}/article"),
        image: String::new(),
        description: String::new(),
        author: String::new(),
        content: String::new(),
        source_entry_id: "generated-entry".into(),
        published_at: NOW.into(),
        created_at: NOW.into(),
        updated_at: NOW.into(),
    }])
    .unwrap();
    let sync = r#"mutation { syncFeedEntryContent(id: "generated-entry") { id image } }"#;
    let denied = query(&schema, sync).await;
    assert_eq!(denied["errors"][0]["message"], "outbound URL targets a disallowed address");
    let unchanged = db.feed_entry_get("generated-entry").unwrap().unwrap();
    assert!(unchanged.content.is_empty() && unchanged.image.is_empty());

    db.feed_update("images", None, Some(&format!("http://{address}/feed.xml")), None, NOW)
        .unwrap().unwrap();
    let synchronized = query(&schema, sync).await;
    assert!(synchronized["errors"].is_null(), "{synchronized}");
    let reference = synchronized["data"]["syncFeedEntryContent"]["image"]
        .as_str()
        .unwrap();
    assert!(reference.starts_with("fid:"), "{synchronized}");
    assert_eq!(
        db.feed_entry_get("generated-entry").unwrap().unwrap().image,
        reference
    );
    let path =
        plain_rs::features::files::app_files::FileStore::new(db.clone(), directory.path().into())
            .resolve(reference.strip_prefix("fid:").unwrap())
            .unwrap();
    assert_eq!(std::fs::read(&path).unwrap(), b"generated article image");
    let listed = query(&schema, r#"{ feedEntry(id: "generated-entry") { image } feedEntries(query: "", offset: 0, limit: 10) { image } }"#).await;
    assert!(listed["errors"].is_null(), "{listed}");
    assert_eq!(listed["data"]["feedEntry"]["image"], reference);
    assert_eq!(listed["data"]["feedEntries"][0]["image"], reference);
    let removed = query(
        &schema,
        r#"mutation { deleteFeedEntries(query: "ids:generated-entry") { affectedCount } }"#,
    )
    .await;
    assert!(removed["errors"].is_null(), "{removed}");
    assert_eq!(removed["data"]["deleteFeedEntries"]["affectedCount"], 1);
    assert!(!path.exists());
    assert!(
        db.app_file_get(
            reference
                .strip_prefix("fid:")
                .unwrap()
                .split('.')
                .next()
                .unwrap()
        )
        .unwrap()
        .is_none()
    );
    server.abort();
    assert!(server.await.unwrap_err().is_cancelled());
}
