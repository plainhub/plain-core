use plain_graphql::EmptyMutation;
use plain_graphql::EmptySubscription;
use plain_graphql::Schema;
use plain_rs::features::files::shares::Service;
use super::*;
use crate::server::ContentServer;
#[tokio::test]
async fn shared_file_rows_read_metadata_directly_without_host_dispatch() {
    let directory = plain_libs::temporary::tempdir().unwrap();
    let folder = directory.path().join("Shared");
    std::fs::create_dir(&folder).unwrap();
    std::fs::write(folder.join("note.txt"), b"shared content").unwrap();
    std::fs::write(folder.join("cover.png"), b"image bytes").unwrap();
    let server = ContentServer::open(&directory.path().join("core")).unwrap();
    let state = server.runtime_state();
    let shares = Service::new(state.db.clone(), state.prefs.clone());
    let share = shares
        .create(plain_rs::features::files::shares::Input {
            name: "Files".into(),
            password: String::new(),
            data: (vec![folder.to_string_lossy().into_owned()])
                .into_iter()
                .map(|path: String| {
                    let path = std::path::PathBuf::from(path);
                    plain_rs::features::files::shares::SharePath {
                        virtual_path: format!("/{}", path.file_name().unwrap().to_str().unwrap()),
                        real_path: path.to_str().unwrap().into(),
                        is_dir: path.is_dir(),
                    }
                })
                .collect(),
            read_only: true,
            expires_at: Some("2099-01-01T00:00:00.123Z".into()),
        })
        .unwrap();
    let (_generation, mut requests) = state.host.connect();
    let schema = Schema::build(Query, EmptyMutation, EmptySubscription)
        .data(Guest {
            state,
            id: share.id.clone(),
        })
        .finish();
    let result = schema
        .execute(
            "{ sharedInfo(relativePath: \"Shared/\") { expiresAt entries { name size mimeType hasThumb } } }",
        )
        .await;
    assert!(result.errors.is_empty(), "{:?}", result.errors);
    let data = result.data.into_json().unwrap();
    assert_eq!(data["sharedInfo"]["expiresAt"], "2099-01-01T00:00:00.123Z");
    let rows = data["sharedInfo"]["entries"].as_array().unwrap();
    assert_eq!(rows.len(), 2);
    let note = rows.iter().find(|row| row["name"] == "note.txt").unwrap();
    assert_eq!(note["size"], 14);
    assert_eq!(note["mimeType"], "text/plain");
    assert_eq!(note["hasThumb"], false);
    let cover = rows.iter().find(|row| row["name"] == "cover.png").unwrap();
    assert_eq!(cover["size"], 11);
    assert_eq!(cover["mimeType"], "image/png");
    assert_eq!(cover["hasThumb"], true);
    shares
        .update(
            &share.id,
            plain_rs::features::files::shares::Input {
                name: "Files".into(),
                password: String::new(),
                read_only: true,
                expires_at: None,
                data: Service::roots(&share).unwrap(),
            },
        )
        .unwrap();
    let response = schema.execute("{ sharedInfo { expiresAt } }").await;
    assert!(response.errors.is_empty(), "{:?}", response.errors);
    assert!(response.data.into_json().unwrap()["sharedInfo"]["expiresAt"].is_null());
    assert!(requests.try_recv().is_err());
    server.stop_core().await;
}

#[test]
fn guest_schema_matches_committed_sdl() {
    let actual = super::schema_builder().finish().sdl();
    if std::env::var_os("UPDATE_GRAPHQL_SCHEMAS").is_some() {
        std::fs::write(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../schema/guest-api.graphqls"),
            &actual,
        )
        .unwrap();
    } else {
        assert_eq!(
            actual,
            include_str!("../../../../../../schema/guest-api.graphqls")
        );
    }
}

#[tokio::test]
async fn guest_password_protects_entries_and_file_credentials() {
    let directory = plain_libs::temporary::tempdir().unwrap();
    let file = directory.path().join("original.txt");
    std::fs::write(&file, b"original").unwrap();
    let server = ContentServer::open(&directory.path().join("core")).unwrap();
    let state = server.runtime_state();
    let service = Service::new(state.db.clone(), state.prefs.clone());
    let row = service
        .create(plain_rs::features::files::shares::Input {
            name: "Protected".into(),
            password: "secret".into(),
            expires_at: None,
            read_only: true,
            data: vec![plain_rs::features::files::shares::SharePath {
                virtual_path: "/public.txt".into(),
                real_path: file.to_str().unwrap().into(),
                is_dir: false,
            }],
        })
        .unwrap();
    let schema = super::schema(state, row.id.clone());
    for password in [None, Some("wrong"), Some("")] {
        let result = schema.execute(plain_graphql::Request::new("query($password:String){sharedInfo(password:$password){urlToken entries{name}}}")
            .variables(plain_graphql::Variables::from_json(plain_libs::serde_json::json!({"password":password})))).await;
        assert!(!result.errors.is_empty());
        assert!(result.data.into_json().unwrap().is_null());
    }
    let result = schema.execute("{sharedInfo(password:\"secret\"){requiresPassword urlToken entries{name relativePath size updatedAt}}}").await;
    assert!(result.errors.is_empty(), "{:?}", result.errors);
    let data = result.data.into_json().unwrap();
    assert_eq!(data["sharedInfo"]["entries"][0]["name"], "public.txt");
    assert_eq!(data["sharedInfo"]["entries"][0]["size"], 8);
    assert_eq!(data["sharedInfo"]["urlToken"], row.url_token);
    assert!(!schema.execute("{sharedInfo{urlToken}}").await.errors.is_empty());
    // Malformed stored paths only affect a query that actually lists entries.
    server.runtime_state().db.with_conn(|conn| {
        conn.execute("UPDATE shares SET data = ?1 WHERE id = ?2", ("not json", &row.id))
    }).unwrap();
    let result = schema.execute("{sharedInfo(password:\"secret\"){urlToken}}").await;
    assert!(result.errors.is_empty(), "{:?}", result.errors);
    assert_eq!(result.data.into_json().unwrap()["sharedInfo"]["urlToken"], row.url_token);
    assert!(!schema.execute("{sharedInfo(password:\"secret\"){entries{name}}}").await.errors.is_empty());
    server.shutdown().await;
}

#[tokio::test]
async fn guest_schema_rejects_excessive_depth_complexity_aliases_and_directives() {
    let schema = schema_builder().finish();
    let ok = schema.execute("{ sharedInfo { urlToken entries { name } } }").await;
    assert!(
        !ok.errors.iter().any(|e| e.message.contains("limit")),
        "{:?}",
        ok.errors
    );

    let aliases = (0..40)
        .map(|i| format!("a{i}: sharedInfo {{ urlToken }}"))
        .collect::<Vec<_>>()
        .join(" ");
    let directives = format!(
        "{{ sharedInfo {} {{ urlToken }} }}",
        "@include(if: true) ".repeat(30)
    );
    // Nesting through introspection-like repetition is not available on the guest
    // schema, so depth is exercised with nested inline fragments.
    let deep_fragments = format!(
        "{{ __schema {{ types {{ fields {{ type {{ {}name{} }} }} }} }} }}",
        "ofType { ".repeat(12),
        " }".repeat(12)
    );
    for (label, query) in [
        ("aliases", format!("{{ {aliases} }}")),
        ("directives", directives),
        ("complexity", format!("{{ {} }}", "sharedInfo { urlToken name readOnly requiresPassword } ".repeat(40))),
        ("depth", deep_fragments),
    ] {
        let response = schema.execute(query).await;
        assert!(
            response
                .errors
                .iter()
                .any(|e| (e.message.contains("cannot be greater") || e.message.contains("too complex") || e.message.contains("too deep") || e.message.contains("nested too deep"))),
            "{label} query should be rejected by a limit: {:?}",
            response.errors
        );
    }
}
