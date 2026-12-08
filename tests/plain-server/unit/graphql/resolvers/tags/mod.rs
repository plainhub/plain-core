use super::mutation::TagsMutation;
use super::query::TagsQuery;
use plain_rs::features::enums::DataType;
use plain_rs::features::tags;
use plain_rs::infrastructure::host::bridge::Host;
use crate::test_support::schema::SchemaFixture as PublicSchema;
use plain_libs::serde_json::{Value, json};
use plain_rs::features::prefs::Prefs;
use plain_rs::infrastructure::db::Db;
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

/// Any host call is a bug for these tests: the whole point is that tags are
/// Rust SQLite rows, so nothing should reach the platform.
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

fn doc(path: &str) -> plain_rs::infrastructure::db::MediaFileMetadata {
    plain_rs::infrastructure::db::MediaFileMetadata {
        album: String::new(),
        album_artist: String::new(),

        data_type: DataType::Doc,
        path: path.to_owned(),
        title: std::path::Path::new(path)
            .file_name()
            .unwrap()
            .to_string_lossy()
            .into_owned(),
        artist: String::new(),
        bucket_id: "b3".to_owned(),
        size_bytes: 10,
        duration_ms: 0,
        width: 0,
        height: 0,
        rotation: 0,
        taken_at: None,
        created_at: "2026-01-02T03:04:05.000Z".to_owned(),
        updated_at: "2026-01-02T03:04:05.000Z".to_owned(),
    }
}

#[tokio::test]
async fn tag_owns_the_relation_type_and_graphql_count() {
    let (_dir, schema) = fixture();
    let response = schema
        .execute(r#"mutation { createTag(type:IMAGE, name:"holiday") { id name type count } }"#)
        .await;
    assert!(response.errors.is_empty(), "{:?}", response.errors);
    let created = response.data.into_json().unwrap();
    let id = created["createTag"]["id"].as_str().unwrap().to_string();
    assert_eq!(created["createTag"]["name"], "holiday");
    assert_eq!(created["createTag"]["count"], 0);
    assert_eq!(created["createTag"]["type"], "IMAGE");

    let response = schema
        .execute(format!(
            r#"mutation {{ updateTagRelations(type:IMAGE, keys:["photo"],
                              addTagIds:["{id}"], removeTagIds:[]) }}"#
        ))
        .await;
    assert!(response.errors.is_empty(), "{:?}", response.errors);
    let stored = database(&schema)
        .with_conn(|conn| {
            conn.query_row(
                "SELECT typeof(t.type), t.type, r.target_key
             FROM tags t JOIN tag_relations r ON r.tag_id=t.id WHERE t.id=?",
                [&id],
                |row| {
                    Ok((
                        row.get::<_, String>(0)?,
                        row.get::<_, String>(1)?,
                        row.get::<_, String>(2)?,
                    ))
                },
            )
        })
        .unwrap();
    assert_eq!(
        stored,
        ("text".into(), "IMAGE".into(), "photo".into())
    );

    let response = schema
        .execute(&format!(
            r#"query {{ tags(type:IMAGE) {{ id name type count }} audio: tags(type:AUDIO) {{ id }} }}"#
        ))
        .await;
    assert!(response.errors.is_empty(), "{:?}", response.errors);
    let data = response.data.into_json().unwrap();
    assert_eq!(data["tags"].as_array().unwrap().len(), 1);
    assert_eq!(data["tags"][0]["id"], id.as_str());
    assert_eq!(data["tags"][0]["type"], "IMAGE");
    assert_eq!(data["tags"][0]["count"], 1);
    // The kind filter is real: an audio list does not see an image tag.
    assert_eq!(data["audio"], json!([]));
}

#[tokio::test]
async fn an_absent_tag_is_omitted_from_the_existing_typed_list() {
    let (_dir, schema) = fixture();
    let response = schema.execute("{tags(type:IMAGE){id}}").await;
    assert!(response.errors.is_empty(), "{:?}", response.errors);
    assert_eq!(response.data.into_json().unwrap()["tags"], json!([]));
}

#[tokio::test]
async fn updating_an_unknown_tag_errors_instead_of_inventing_one() {
    let (_dir, schema) = fixture();
    let response = schema
        .execute(r#"mutation { updateTag(id:"nope", name:"x") { id } }"#)
        .await;
    assert_eq!(response.errors.len(), 1);
    assert!(response.errors[0].message.contains("not found"));
}

#[tokio::test]
async fn deleting_a_tag_drops_its_relations_too() {
    let (_dir, schema) = fixture();
    let response = schema
        .execute(r#"mutation { createTag(type:DOC, name:"pdf") { id } }"#)
        .await;
    let id = response.data.into_json().unwrap()["createTag"]["id"]
        .as_str()
        .unwrap()
        .to_string();
    let response = schema
        .execute(&format!(
            r#"mutation {{ updateTagRelations(type:DOC, keys:["d1"],
                              addTagIds:["{id}"], removeTagIds:[]) }}"#
        ))
        .await;
    assert!(response.errors.is_empty(), "{:?}", response.errors);
    let response = schema.execute(r#"query { tagKeys(id:"IGNORED") } "#).await;
    assert!(response.errors.is_empty(), "{:?}", response.errors);

    let response = schema
        .execute(&format!(r#"mutation {{ deleteTag(id:"{id}") }}"#))
        .await;
    assert!(response.errors.is_empty(), "{:?}", response.errors);
    let response = schema
        .execute(&format!(r#"query {{ keys: tagKeys(id:"{id}") }}"#))
        .await;
    assert!(response.errors.is_empty(), "{:?}", response.errors);
    assert_eq!(response.data.into_json().unwrap()["keys"], json!([]));
}

#[tokio::test]
async fn relations_are_listed_for_the_requested_keys_and_kind() {
    let (_dir, schema) = fixture();
    let response = schema
        .execute(
            r#"mutation { a: createTag(type:VIDEO, name:"v") { id }
                             b: createTag(type:VIDEO, name:"w") { id } }"#,
        )
        .await;
    let data = response.data.into_json().unwrap();
    let a = data["a"]["id"].as_str().unwrap().to_string();
    let b = data["b"]["id"].as_str().unwrap().to_string();
    let response = schema
        .execute(&format!(
            r#"mutation {{ one: updateTagRelations(type:VIDEO, keys:["k1"],
                                    addTagIds:["{a}"], removeTagIds:[])
                              two: updateTagRelations(type:VIDEO, keys:["k2"],
                                    addTagIds:["{a}"], removeTagIds:[])
                              rel: updateTagRelations(type:VIDEO, keys:["k1"],
                                    addTagIds:["{b}"], removeTagIds:["{a}"]) }}"#
        ))
        .await;
    assert!(response.errors.is_empty(), "{:?}", response.errors);

    let response = schema
        .execute(r#"query { tagRelations(type:VIDEO, keys:["k1","k2","k3"]) { tagId key } }"#)
        .await;
    assert!(response.errors.is_empty(), "{:?}", response.errors);
    let rows = response.data.into_json().unwrap();
    let rows = rows["tagRelations"].as_array().unwrap();
    // k3 was never touched, so it contributes nothing.
    assert_eq!(rows.len(), 2);
    // The last mutation moved k1 from a to b; k2 still has a.
    let k1 = rows
        .iter()
        .find(|row| row["key"] == "k1")
        .expect("k1 relation");
    let k2 = rows
        .iter()
        .find(|row| row["key"] == "k2")
        .expect("k2 relation");
    assert_eq!(k1["tagId"], b.as_str());
    assert_eq!(k2["tagId"], a.as_str());
}

/// A relation may only point at a tag of the same kind — the library
/// rejects a mismatch rather than filing an image tag under a video.
#[tokio::test]
async fn a_relation_cannot_cross_kinds() {
    let (_dir, schema) = fixture();
    let response = schema
        .execute(r#"mutation { createTag(type:IMAGE, name:"i") { id } }"#)
        .await;
    let id = response.data.into_json().unwrap()["createTag"]["id"]
        .as_str()
        .unwrap()
        .to_string();
    let response = schema
        .execute(&format!(
            r#"mutation {{ updateTagRelations(type:VIDEO, keys:["k1"],
                              addTagIds:["{id}"], removeTagIds:[]) }}"#
        ))
        .await;
    assert_eq!(response.errors.len(), 1);
    assert!(response.errors[0].message.contains("tag type mismatch"));
    let response = schema
        .execute(r#"query { tagRelations(type:VIDEO, keys:["k1"]) { key } }"#)
        .await;
    assert!(response.errors.is_empty(), "{:?}", response.errors);
    assert_eq!(
        response.data.into_json().unwrap()["tagRelations"],
        json!([])
    );
}

#[tokio::test]
async fn adding_a_tag_to_a_query_attaches_it_to_every_match() {
    let (_dir, schema) = fixture();
    let stored = database(&schema)
        .record_media_files(&[
            doc("/storage/Docs/report-a.pdf"),
            doc("/storage/Docs/report-b.pdf"),
        ])
        .unwrap();
    let response = schema
        .execute(r#"mutation { createTag(type:DOC, name:"work") { id } }"#)
        .await;
    let id = response.data.into_json().unwrap()["createTag"]["id"]
        .as_str()
        .unwrap()
        .to_string();
    let response = schema
        .execute(&format!(
            r#"mutation {{ addToTags(type:DOC, tagIds:["{id}"], query:"text:report") }}"#
        ))
        .await;
    assert!(response.errors.is_empty(), "{:?}", response.errors);
    let response = schema
        .execute(&format!(r#"query {{ tagKeys(id:"{id}") }}"#))
        .await;
    assert!(response.errors.is_empty(), "{:?}", response.errors);
    let keys = response.data.into_json().unwrap()["tagKeys"]
        .as_array()
        .unwrap()
        .iter()
        .map(|key| key.as_str().unwrap().to_string())
        .collect::<std::collections::HashSet<_>>();
    assert_eq!(
        keys,
        stored
            .iter()
            .map(|row| row.id.clone())
            .collect::<std::collections::HashSet<_>>()
    );
}

#[tokio::test]
async fn removing_a_tag_takes_it_off_every_match() {
    let (_dir, schema) = fixture();
    let stored = database(&schema)
        .record_media_files(&[doc("/storage/Docs/x1.pdf"), doc("/storage/Docs/x2.pdf")])
        .unwrap();
    let response = schema
        .execute(r#"mutation { createTag(type:DOC, name:"work") { id } }"#)
        .await;
    let id = response.data.into_json().unwrap()["createTag"]["id"]
        .as_str()
        .unwrap()
        .to_string();
    for row in &stored {
        let query = format!(
            r#"mutation {{ updateTagRelations(type:DOC, keys:["{}"], addTagIds:["{id}"], removeTagIds:[]) }}"#,
            row.id
        );
        let response = schema.execute(&query).await;
        assert!(response.errors.is_empty(), "{:?}", response.errors);
    }
    let response = schema
        .execute(&format!(
            r#"mutation {{ removeFromTags(type:DOC, tagIds:["{id}"], query:"text:x") }}"#
        ))
        .await;
    assert!(response.errors.is_empty(), "{:?}", response.errors);
    let response = schema
        .execute(&format!(r#"query {{ tagKeys(id:"{id}") }}"#))
        .await;
    assert!(response.errors.is_empty(), "{:?}", response.errors);
    assert_eq!(response.data.into_json().unwrap()["tagKeys"], json!([]));
}

/// A blank query matches every row of the kind. Refusing it is the only
/// thing standing between a client bug and tagging the whole library.
#[tokio::test]
async fn a_blank_query_is_refused_before_the_platform_is_touched() {
    let (_dir, schema) =
        fixture_with(|method, _| panic!("the platform must not be asked: {method}"));
    let response = schema
        .execute(r#"mutation { createTag(type:DOC, name:"work") { id } }"#)
        .await;
    let id = response.data.into_json().unwrap()["createTag"]["id"]
        .as_str()
        .unwrap()
        .to_string();
    for name in ["addToTags", "removeFromTags"] {
        for filter in crate::test_support::BLANK_QUERY_INPUTS {
            let document = format!("mutation {{ {name}(type:DOC,tagIds:[{id:?}],query:{}) }}", json!(filter));
            let response = schema.execute(&document).await;
            assert_eq!(response.errors.len(), 1, "{document}");
            assert_eq!(response.errors[0].message, "explicit query required");
        }
    }
}

#[tokio::test]
async fn notes_and_feed_entries_tag_selected_ids_without_host_or_body_reads() {
    use plain_graphql::{EmptySubscription, Schema};
    use plain_libs::rusqlite::hooks::{AuthAction, AuthContext, Authorization};
    let db = Arc::new(Db::open(std::path::Path::new(":memory:")).unwrap());
    let now = "2026-01-02T03:04:05.000Z";
    for id in ["selected", "neighbor"] {
        db.note_save(&format!("note-{id}"), id, "body", now)
            .unwrap();
        db.with_conn(|connection| connection.execute(
            "INSERT INTO feed_entries(id,title,url,image,description,author,content,feed_id,source_entry_id,published_at,is_read,created_at,updated_at) VALUES(?1,?1,'https://example.invalid/','','','','body','feed',?1,?2,0,?2,?2)",
            plain_libs::rusqlite::params![format!("feed-{id}"), now],
        )).unwrap();
    }
    db.with_conn(|connection| {
        connection
            .authorizer(Some(|context: AuthContext<'_>| match context.action {
                AuthAction::Read {
                    table_name: "notes" | "feed_entries",
                    column_name,
                } if !["id", "deleted_at"].contains(&column_name) => Authorization::Deny,
                _ => Authorization::Allow,
            }))
            .unwrap()
    });
    let host = Arc::new(Host::default());
    let (generation, mut requests) = host.connect();
    let schema = Schema::build(TagsQuery, TagsMutation, EmptySubscription)
        .data(db.clone())
        .data(host.clone())
        .finish();
    for (kind, name, selected) in [
        (DataType::Note, "NOTE", "note-selected"),
        (DataType::FeedEntry, "FEED_ENTRY", "feed-selected"),
    ] {
        let tag = tags::create_tag(&db, kind, name).unwrap();
        for action in ["addToTags", "removeFromTags"] {
            if action == "removeFromTags" {
                assert_eq!(tags::keys_for_tag(&db, &tag.id).unwrap(), [selected]);
            }
            for query in [
                "".to_owned(),
                " \t\n".to_owned(),
                "all:false".to_owned(),
                "unsupported_scope:value".to_owned(),
                format!("ids:{selected}"),
            ] {
                let request = plain_graphql::Request::new(format!(
                    "mutation($q:String!){{ {action}(type:{name},tagIds:[\"{}\"],query:$q) }}",
                    tag.id
                ))
                .variables(plain_graphql::Variables::from_json(json!({"q":&query})));
                let response = tokio::select! {
                    response = schema.execute(request) => response,
                    request = requests.recv() => panic!("unexpected host request {request:?}"),
                };
                if query == format!("ids:{selected}") {
                    assert!(response.errors.is_empty(), "{:?}", response.errors);
                } else {
                    assert!(
                        !response.errors.is_empty(),
                        "accepted unsafe scope {query:?}"
                    );
                    let expected = if action == "removeFromTags" {
                        vec![selected.to_owned()]
                    } else {
                        vec![]
                    };
                    assert_eq!(tags::keys_for_tag(&db, &tag.id).unwrap(), expected);
                }
            }
        }
        assert!(tags::keys_for_tag(&db, &tag.id).unwrap().is_empty());
    }
    assert!(requests.try_recv().is_err());
    host.disconnect(generation);
}

#[tokio::test]
async fn the_contract_tag_type_carries_no_numeric_kind() {
    // The list it came from implies the kind, so a `type` field would be a
    // second, disagreeing source for the same fact.
    let (_dir, schema) = fixture();
    let response = schema
        .execute(r#"mutation { createTag(type:IMAGE, name:"x") { id name count } }"#)
        .await;
    assert!(response.errors.is_empty(), "{:?}", response.errors);
    let data = response.data.into_json().unwrap();
    let tag = &data["createTag"];
    assert!(tag.get("type").is_none(), "{tag}");
}
