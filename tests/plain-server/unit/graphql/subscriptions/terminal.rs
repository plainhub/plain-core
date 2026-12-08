use super::*;
use crate::graphql::executor::{RequestContext, execute_graphql, subscription_stream};
use plain_graphql::Request;
use plain_rs::features::services::sessions;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::Duration;
use tokio::sync::mpsc;

#[tokio::test]
async fn terminal_resumes_same_shell_with_detached_output_and_stops_on_revoke_or_exit() {
    let dir = plain_libs::temporary::tempdir().unwrap();
    let server = crate::server::ContentServer::open(dir.path()).unwrap();
    let state = server.runtime_state();
    let (generation, mut requests) = state.host.connect();
    let host = state.host.clone();
    let (stopped, mut stops) = mpsc::unbounded_channel();
    let should_exit = Arc::new(AtomicBool::new(false));
    let detached_output = Arc::new(AtomicBool::new(false));
    let starts = Arc::new(AtomicUsize::new(0));
    let finish = should_exit.clone();
    let extra = detached_output.clone();
    let started = starts.clone();
    let fixture = tokio::spawn(async move {
        let mut reads = 0;
        let mut redraw = false;
        while let Some(request) = requests.recv().await {
            let params = &request["params"];
            let result = match request["method"].as_str().unwrap() {
                "terminalStart" => {
                    assert_eq!(params["cols"], 80);
                    assert_eq!(params["rows"], 24);
                    reads = 0;
                    redraw = false;
                    started.fetch_add(1, Ordering::Relaxed);
                    json!(true)
                }
                "terminalRead" => {
                    reads += 1;
                    if reads == 1 {
                        json!({"type":"OUTPUT","data":"G1sySg=="})
                    } else if std::mem::take(&mut redraw) {
                        json!({"type":"OUTPUT","data":"Yw=="})
                    } else if extra.swap(false, Ordering::Relaxed) {
                        json!({"type":"OUTPUT","data":"Yg=="})
                    } else if finish.load(Ordering::Relaxed) {
                        json!({"type":"EXITED","exitCode":0})
                    } else {
                        tokio::time::sleep(Duration::from_millis(5)).await;
                        json!(null)
                    }
                }
                "terminalInput" => {
                    assert_eq!(params["data"], "YQ==");
                    json!(true)
                }
                "terminalResize" => {
                    assert_eq!(params["cols"], 101);
                    assert_eq!(params["rows"], 25);
                    redraw = true;
                    json!(true)
                }
                "terminalStop" => {
                    stopped
                        .send(params["id"].as_str().unwrap().to_owned())
                        .unwrap();
                    json!(true)
                }
                _ => json!(null),
            };
            let _ = host.reply(generation, json!({"id": request["id"], "result": result}));
        }
    });
    let document = || {
        Request::new(
            "subscription { terminal(cols: 80, rows: 24) { type id data exitCode cols rows } }",
        )
    };
    for (kind, end) in [
        (SessionType::Login, "drop"),
        (SessionType::ApiToken, "revoke"),
        (SessionType::Login, "exit"),
    ] {
        let mut session = sessions::create(&state, "Terminal fixture".into()).unwrap();
        session.r#type = kind;
        state.db.session_save(&session).unwrap();
        let base = RequestContext::authenticated_remote(state.clone(), session.client_id.clone());
        let context = base
            .clone()
            .with_verified_session(token_key(&session.token).unwrap().to_vec());
        let mut unauthorized = subscription_stream(state.clone(), document(), base);
        assert!(!unauthorized.next().await.unwrap().errors.is_empty());
        let mut stream = subscription_stream(state.clone(), document(), context.clone());
        let opened = stream.next().await.unwrap();
        assert!(opened.errors.is_empty(), "{:?}", opened.errors);
        let opened = opened.data.into_json().unwrap();
        let id = opened["terminal"]["id"].as_str().unwrap();
        assert_eq!(opened["terminal"]["type"], "OPENED");
        assert_eq!(opened["terminal"]["cols"], 80);
        assert_eq!(opened["terminal"]["rows"], 24);
        assert_eq!(
            stream.next().await.unwrap().data.into_json().unwrap()["terminal"]["type"],
            "REPLAYED"
        );
        let output = stream.next().await.unwrap();
        assert!(output.errors.is_empty(), "{:?}", output.errors);
        assert_eq!(
            output.data.into_json().unwrap()["terminal"],
            json!({"type":"OUTPUT","id":null,"data":"G1sySg==","exitCode":null,"cols":null,"rows":null})
        );

        let other = sessions::create(&state, "Other fixture".into()).unwrap();
        let other_context =
            RequestContext::authenticated_remote(state.clone(), other.client_id.clone())
                .with_verified_session(token_key(&other.token).unwrap().to_vec());
        let input = || {
            Request::new(format!(
                "mutation {{ terminalInput(id: \"{id}\", data: \"YQ==\") }}"
            ))
        };
        let resize = || {
            Request::new(format!(
                "mutation {{ terminalResize(id: \"{id}\", cols: 101, rows: 25) }}"
            ))
        };
        assert!(
            !execute_graphql(&state.public, input(), other_context.clone())
                .await
                .errors
                .is_empty()
        );
        assert!(
            !execute_graphql(&state.public, resize(), other_context)
                .await
                .errors
                .is_empty()
        );
        let response = execute_graphql(&state.public, input(), context.clone()).await;
        assert!(response.errors.is_empty(), "{:?}", response.errors);
        assert_eq!(response.data.into_json().unwrap()["terminalInput"], true);
        let response = execute_graphql(&state.public, resize(), context.clone()).await;
        assert!(response.errors.is_empty(), "{:?}", response.errors);
        assert_eq!(response.data.into_json().unwrap()["terminalResize"], true);
        let resized =
            json!({"type":"RESIZED","id":null,"data":null,"exitCode":null,"cols":101,"rows":25});
        assert_eq!(
            stream.next().await.unwrap().data.into_json().unwrap()["terminal"],
            resized
        );
        assert_eq!(
            stream.next().await.unwrap().data.into_json().unwrap()["terminal"]["data"],
            "Yw=="
        );

        let mut concurrent = subscription_stream(
            state.clone(),
            document(),
            RequestContext::authenticated_remote(state.clone(), other.client_id.clone())
                .with_verified_session(token_key(&other.token).unwrap().to_vec()),
        );
        assert!(!concurrent.next().await.unwrap().errors.is_empty());
        drop(concurrent);
        match end {
            "drop" => {
                let before = starts.load(Ordering::Relaxed);
                drop(stream);
                assert!(stops.try_recv().is_err());
                detached_output.store(true, Ordering::Relaxed);
                let shell = state.terminal.0.lock().unwrap().clone().unwrap();
                tokio::time::timeout(Duration::from_secs(3), async {
                    loop {
                        if shell
                            .transcript
                            .lock()
                            .unwrap()
                            .scrollback
                            .back()
                            .is_some_and(|event| event.data.as_deref() == Some("Yg=="))
                        {
                            break;
                        }
                        tokio::time::sleep(Duration::from_millis(5)).await;
                    }
                })
                .await
                .unwrap();
                let reconnect = Request::new(
                    "subscription { terminal(cols: 91, rows: 29) { type id data exitCode cols rows } }",
                );
                stream = subscription_stream(state.clone(), reconnect, context.clone());
                let resumed = stream.next().await.unwrap().data.into_json().unwrap();
                assert_eq!(resumed["terminal"]["id"], id);
                assert_eq!(resumed["terminal"]["cols"], 80);
                assert_eq!(resumed["terminal"]["rows"], 24);
                assert_eq!(
                    stream.next().await.unwrap().data.into_json().unwrap()["terminal"]["data"],
                    "G1sySg=="
                );
                assert_eq!(
                    stream.next().await.unwrap().data.into_json().unwrap()["terminal"],
                    resized
                );
                assert_eq!(
                    stream.next().await.unwrap().data.into_json().unwrap()["terminal"]["data"],
                    "Yw=="
                );
                assert_eq!(
                    stream.next().await.unwrap().data.into_json().unwrap()["terminal"]["data"],
                    "Yg=="
                );
                assert_eq!(
                    stream.next().await.unwrap().data.into_json().unwrap()["terminal"]["type"],
                    "REPLAYED"
                );
                assert_eq!(starts.load(Ordering::Relaxed), before);
                state.db.session_delete(&session.client_id).unwrap();
            }
            "revoke" => {
                state.db.session_delete(&session.client_id).unwrap();
                let error = tokio::time::timeout(Duration::from_secs(3), stream.next())
                    .await
                    .unwrap()
                    .unwrap();
                assert!(!error.errors.is_empty());
            }
            "exit" => {
                should_exit.store(true, Ordering::Relaxed);
                let event = tokio::time::timeout(Duration::from_secs(3), stream.next())
                    .await
                    .unwrap()
                    .unwrap();
                assert!(event.errors.is_empty(), "{:?}", event.errors);
                assert_eq!(
                    event.data.into_json().unwrap()["terminal"],
                    json!({"type":"EXITED","id":null,"data":null,"exitCode":0,"cols":null,"rows":null})
                );
                assert!(stream.next().await.is_none());
            }
            _ => {}
        }
        drop(stream);
        if end != "exit" {
            assert_eq!(
                tokio::time::timeout(Duration::from_secs(3), stops.recv())
                    .await
                    .unwrap()
                    .unwrap(),
                id
            );
        } else {
            assert!(stops.try_recv().is_err());
        }
        // Observe the stop reply before opening a new subscription.
        tokio::time::timeout(Duration::from_secs(3), async {
            while state.terminal.0.lock().unwrap().is_some() {
                tokio::task::yield_now().await;
            }
        })
        .await
        .unwrap();
    }
    fixture.abort();
    server.stop_core().await;
}

#[test]
fn terminal_rejects_invalid_input_or_dimensions() {
    assert!(valid_data("AA=="));
    assert!(!valid_data(""));
    assert!(!valid_data("!!!!"));
    assert!(!valid_data(&"AAAA".repeat(MAX_CHUNK_BYTES / 3 + 1)));
    assert!(dimensions(1000, 1).is_ok());
    assert!(dimensions(1001, 1).is_err());
    assert!(dimensions(1, 0).is_err());
}

#[test]
fn terminal_preserves_no_permission_without_exposing_other_host_details() {
    let denied = terminal_host_error("NO_PERMISSION".into());
    let generic = terminal_host_error("private host detail".into());
    assert_eq!(denied.message, "NO_PERMISSION");
    assert_eq!(generic.message, "Terminal unavailable");
}

#[test]
fn terminal_replay_keeps_recent_output_with_a_bounded_memory_budget() {
    let mut transcript = TerminalTranscript::default();
    fn output(data: String) -> TerminalEvent {
        TerminalEvent {
            data: Some(data),
            ..TerminalEvent::new(TerminalEventType::Output)
        }
    }
    transcript.push(TerminalEvent::size(TerminalEventType::Resized, (101, 25)));
    transcript.push(output("old".to_owned()));
    for _ in 0..MAX_SCROLLBACK_BYTES.div_ceil(MAX_ENCODED_BYTES) {
        transcript.push(output("a".repeat(MAX_ENCODED_BYTES)));
    }
    transcript.push(output("recent".to_owned()));
    assert!(transcript.bytes <= MAX_SCROLLBACK_BYTES);
    assert!(transcript.first > 0);
    assert_eq!(transcript.first_size, Some((101, 25)));
    assert_eq!(
        transcript
            .scrollback
            .back()
            .and_then(|event| event.data.as_deref()),
        Some("recent")
    );
}
