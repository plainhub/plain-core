use plain_libs::protocols::http_client;
#[path = "../../support/filesystem.rs"]
mod filesystem;
pub(crate) use filesystem::public_directory;

pub(crate) const BLANK_QUERY_INPUTS: [&str; 3] = ["", " \t\n", "\u{a0}"];

pub(crate) async fn graphql_http(
    port: u16,
    token: &str,
    query: &str,
) -> plain_libs::serde_json::Value {
    graphql_http_variables(port, token, query, plain_libs::serde_json::json!({})).await
}

pub(crate) async fn graphql_http_variables(
    port: u16,
    token: &str,
    query: &str,
    variables: plain_libs::serde_json::Value,
) -> plain_libs::serde_json::Value {
    let response = http_client::builder()
        .build()
        .unwrap()
        .post(format!("http://127.0.0.1:{port}/graphql"))
        .bearer_auth(token)
        .header("content-type", "application/json")
        .body(plain_libs::serde_json::json!({"query":query,"variables":variables}).to_string())
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 200);
    plain_libs::serde_json::from_slice(&response.bytes().await.unwrap()).unwrap()
}

pub(crate) fn acknowledge_host_callback(
    host: &plain_rs::infrastructure::host::bridge::Host,
    generation: u64,
    request: &plain_libs::serde_json::Value,
) -> bool {
    if !matches!(
        request["method"].as_str(),
        Some(
            "systemWebLoginRequested"
                | "systemWebLoginClosed"
                | "systemWebLoginCompleted"
                | "systemWebLoginSnapshot"
                | "peerNotificationsChanged"
                | "peerClipboardChanged"
                | "onlineClientsChanged"
                | "httpServerStatusChanged"
                | "clipboardHistoryRefresh"
                | "dlnaRendererChanged"
                | "dlnaRendererRefresh"
                | "downloadsRefresh"
                | "peerTransportsChanged"
                | "appUpdateDownloadChanged"
                | "dlnaSenderChanged"
                | "feedSyncChanged"
                | "audioPlaybackRefresh"
                | "audioLibraryRefresh"
                | "networkInterfacesChanged"
                | "pairingSucceeded"
        )
    ) {
        return false;
    }
    host.reply(
        generation,
        plain_libs::serde_json::json!({"id":request["id"],"result":null}),
    )
    .unwrap();
    true
}

pub(crate) struct HostRequests {
    host: std::sync::Arc<plain_rs::infrastructure::host::bridge::Host>,
    generation: u64,
    incoming: tokio::sync::mpsc::Receiver<plain_libs::serde_json::Value>,
}

impl HostRequests {
    pub(crate) fn connect(
        host: &std::sync::Arc<plain_rs::infrastructure::host::bridge::Host>,
    ) -> (u64, Self) {
        let (generation, incoming) = host.connect();
        (
            generation,
            Self {
                host: host.clone(),
                generation,
                incoming,
            },
        )
    }
    pub(crate) async fn recv(&mut self) -> Option<plain_libs::serde_json::Value> {
        loop {
            let request = self.incoming.recv().await?;
            if !acknowledge_host_callback(&self.host, self.generation, &request) {
                return Some(request);
            }
        }
    }
    pub(crate) fn try_recv(
        &mut self,
    ) -> Result<plain_libs::serde_json::Value, tokio::sync::mpsc::error::TryRecvError> {
        loop {
            let request = self.incoming.try_recv()?;
            if !acknowledge_host_callback(&self.host, self.generation, &request) {
                return Ok(request);
            }
        }
    }
}

pub(crate) mod schema;

pub(crate) fn hardware_host(state: &crate::server::ServerState) -> tokio::task::JoinHandle<()> {
    use plain_libs::serde_json::json;
    let (generation, mut requests) = state.host.connect();
    let host = state.host.clone();
    tokio::spawn(async move {
        while let Some(request) = requests.recv().await {
            let result = match request["method"].as_str() {
                Some("systemCapabilities") => {
                    json!(["HARDWARE_SPEAKER", "HARDWARE_MICROPHONE", "HARDWARE_CAMERA"])
                }
                Some("systemRequestCameraKeyFrame") => json!(true),
                Some("systemCameraControls" | "systemSetCameraZoom" | "systemSetCameraTorch") => json!({
                    "minZoomPercent":50,
                    "maxZoomPercent":400, "zoomPercent":200, "torchAvailable":true, "torch":true
                }),
                _ => json!(null),
            };
            let _ = host.reply(generation, json!({"id":request["id"],"result":result}));
        }
    })
}
