use super::*;
use crate::graphql::executor::{RequestContext, execute_graphql, subscription_stream};
use plain_graphql::Request;
use plain_rs::features::services::sessions;

#[tokio::test]
async fn terminal_login_and_api_token_can_stream_their_own_output() {
    let dir = plain_libs::temporary::tempdir().unwrap();
    let server = crate::server::ContentServer::open(dir.path()).unwrap();
    let state = server.runtime_state();
    let (generation, mut requests) = state.host.connect();
    let host = state.host.clone();
    let fixture = tokio::spawn(async move {
        let mut reads = 0;
        while let Some(request) = requests.recv().await {
            let result = match request["method"].as_str() {
                Some("terminalStart") => {
                    assert_eq!(request["params"]["command"], "ip a");
                    reads = 0;
                    json!(true)
                }
                Some("terminalRead") => {
                    reads += 1;
                    match reads {
                        1 => json!({"type":"STDOUT","text":"1: lo\n"}),
                        2 => json!({"type":"STDERR","text":"42%\r"}),
                        _ => json!({"type":"EXITED","exitCode":0}),
                    }
                }
                Some("terminalStop") => json!(true),
                Some(_) => json!(null),
                None => continue,
            };
            host.reply(generation, json!({"id": request["id"], "result": result}))
                .unwrap();
        }
    });
    for kind in [SessionType::Login, SessionType::ApiToken] {
        let mut session = sessions::create(&state, "Terminal fixture".into()).unwrap();
        session.r#type = kind;
        state.db.session_save(&session).unwrap();
        let base = RequestContext::authenticated_remote(state.clone(), session.client_id.clone());
        let key = token_key(&session.token).unwrap();
        let context = base.clone().with_verified_session(key.to_vec());
        let run = || Request::new(r#"mutation { runCmd(command: "ip a") }"#);
        assert!(
            !execute_graphql(&state.public, run(), base)
                .await
                .errors
                .is_empty()
        );
        let run = execute_graphql(&state.public, run(), context.clone()).await;
        assert!(run.errors.is_empty(), "{:?}", run.errors);
        let id = run.data.into_json().unwrap()["runCmd"]
            .as_str()
            .unwrap()
            .to_owned();
        let document = || {
            Request::new(format!(
                "subscription {{ cmdEvents(id: \"{id}\") {{ type text exitCode }} }}"
            ))
        };
        let other = sessions::create(&state, "Other fixture".into()).unwrap();
        let other = RequestContext::authenticated_remote(state.clone(), other.client_id)
            .with_verified_session(token_key(&other.token).unwrap().to_vec());
        let mut wrong = subscription_stream(state.clone(), document(), other);
        assert!(!wrong.next().await.unwrap().errors.is_empty());
        let output: Vec<_> = subscription_stream(state.clone(), document(), context)
            .collect()
            .await;
        let data: Vec<_> = output
            .into_iter()
            .map(|response| {
                assert!(response.errors.is_empty(), "{:?}", response.errors);
                response.data.into_json().unwrap()["cmdEvents"].clone()
            })
            .collect();
        assert_eq!(
            data,
            vec![
                json!({"type":"STDOUT","text":"1: lo\n","exitCode":null}),
                json!({"type":"STDERR","text":"42%\r","exitCode":null}),
                json!({"type":"EXITED","text":null,"exitCode":0}),
            ]
        );
    }
    fixture.abort();
    server.stop_core().await;
}

#[test]
fn terminal_bounded_output_keeps_final_result() {
    let mut output = Output::default();
    for n in 0..OUTPUT_EVENTS + 2 {
        output.push(CmdEvent {
            r#type: CmdEventType::Stdout,
            text: Some(n.to_string()),
            exit_code: None,
        });
    }
    output.push(CmdEvent {
        r#type: CmdEventType::Exited,
        text: None,
        exit_code: Some(0),
    });
    let mut position = 0;
    assert!(matches!(
        output.read(&mut position).unwrap().unwrap().r#type,
        CmdEventType::OutputTruncated
    ));
    assert_eq!(position, 3);
    for _ in 0..OUTPUT_EVENTS - 1 {
        assert!(matches!(
            output.read(&mut position).unwrap().unwrap().r#type,
            CmdEventType::Stdout
        ));
    }
    let final_event = output.read(&mut position).unwrap().unwrap();
    assert!(final_event.terminal());
    assert_eq!(final_event.exit_code, Some(0));
    assert!(output.read(&mut position).is_none());
}
