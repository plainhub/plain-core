use plain_rs::features::prefs::Prefs;
use plain_rs::infrastructure::db::Db;
use std::sync::Arc;

pub(crate) fn runtime(
    host: Arc<plain_rs::infrastructure::host::bridge::Host>,
    events: tokio::sync::broadcast::Sender<plain_rs::infrastructure::events::WsEvent>,
    prefs: Arc<Prefs>,
    db: Arc<Db>,
    directory: std::path::PathBuf,
) -> (plain_rs::runtime::Runtime, tokio::sync::watch::Sender<bool>) {
    struct Clients;
    impl plain_rs::infrastructure::host::client_connections::ClientConnections for Clients {
        fn close(&self, _: Option<&str>) {}
        fn revoke(&self, _: &str) -> Result<(), String> {
            Ok(())
        }
        fn contains(&self, _: &str) -> bool {
            false
        }
    }
    let data = plain_rs::infrastructure::data_paths::directory::DataDirectory::open(
        &directory,
        &directory.join("cache"),
    )
    .unwrap();
    let (runtime, stop) = plain_rs::runtime::Runtime::from_storage(
        &directory,
        &plain_libs::crypto::gen_token(),
        prefs,
        host,
        Arc::new(Clients),
        db,
        data,
        events,
    )
    .unwrap();
    (runtime, stop)
}

pub(crate) fn build(
    host: Arc<plain_rs::infrastructure::host::bridge::Host>,
    events: tokio::sync::broadcast::Sender<plain_rs::infrastructure::events::WsEvent>,
    prefs: Arc<Prefs>,
    db: Arc<Db>,
    directory: std::path::PathBuf,
) -> SchemaFixture {
    let (runtime, stop) = runtime(host, events, prefs, db, directory);
    SchemaFixture {
        schema: crate::graphql::schemas::public::build_with_runtime(runtime),
        _stop: stop,
    }
}

pub(crate) struct SchemaFixture {
    schema: crate::graphql::schemas::public::PublicSchema,
    _stop: tokio::sync::watch::Sender<bool>,
}
impl std::ops::Deref for SchemaFixture {
    type Target = crate::graphql::schemas::public::PublicSchema;
    fn deref(&self) -> &Self::Target {
        &self.schema
    }
}

pub(crate) async fn completed_file_task(
    files: &plain_rs::features::services::files::file_tasks::FileTasks,
    events: &tokio::sync::broadcast::Sender<plain_rs::infrastructure::events::WsEvent>,
    client: &str,
    receipt: &plain_libs::serde_json::Value,
) -> plain_libs::serde_json::Value {
    use plain_rs::features::files::tasks::FileTaskStatus;
    assert_eq!(receipt["status"], "QUEUED", "{receipt}");
    let id = receipt["id"].as_str().unwrap();
    let mut updates = events.subscribe();
    let task = tokio::time::timeout(std::time::Duration::from_secs(5), async {
        loop {
            let task = files.list(client.into(), format!("ids:{id}")).await.unwrap().remove(0);
            if matches!(task.status, FileTaskStatus::Done | FileTaskStatus::Error) {
                break task;
            }
            let _ = updates.recv().await.unwrap();
        }
    }).await.unwrap();
    plain_libs::serde_json::json!({
        "id": task.id, "type": task.kind, "status": task.status, "error": task.error,
        "completedPaths": task.completed_paths.into_iter().chain(task.completed_ops.into_iter().map(|op| op.src)).collect::<Vec<_>>(),
    })
}

impl SchemaFixture {
    pub(crate) async fn complete_file_task(
        &self,
        client: &str,
        response: plain_graphql::Response,
        field: &str,
    ) -> plain_libs::serde_json::Value {
        let data = response.data.into_json().unwrap();
        completed_file_task(self.data::<Arc<plain_rs::features::services::files::file_tasks::FileTasks>>().unwrap(), self.data().unwrap(), client, &data[field]).await
    }
}
