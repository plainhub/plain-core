use super::*;

#[test]
fn stereo_packets_require_whole_frames_and_respect_the_limit() {
    assert!(valid_pcm_packet(&[])); // keepalive
    assert!(valid_pcm_packet(&[0; 4]));
    assert!(valid_pcm_packet(&[0; MAX_AUDIO_BYTES]));
    assert!(!valid_pcm_packet(&[0; 2]));
    assert!(!valid_pcm_packet(&[0; MAX_AUDIO_BYTES + 4]));
}

#[test]
fn hardware_inputs_validate_kind_size_and_framing() {
    use HardwareType::*;
    assert!(valid_capture(Microphone, &[0; 1920], false));
    assert!(!valid_capture(Microphone, &[], false));
    assert!(!valid_capture(Microphone, &[0; 3], false));
    assert!(!valid_capture(Microphone, &[0; MAX_AUDIO_BYTES + 2], false));
    assert!(!valid_capture(Speaker, &[0; 4], false));
    assert!(!valid_capture(Camera, &[0; 1920], false));
    assert!(!valid_capture(Camera, &[255, 216, 0], false));
    assert!(!valid_capture(Camera, &[255, 216, 0, 255, 217], false));
    let mut packet = vec![
        0x56, 0x19, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 1, 0x67,
    ];
    assert!(valid_capture(Camera, &packet, false));
    for n in 0..packet.len() {
        assert!(!valid_capture(Camera, &packet[..n], false));
    }
    packet[1] |= VIDEO_HEVC;
    assert!(!valid_capture(Camera, &packet, false));
    assert!(valid_capture(Camera, &packet, true));
    for turns in 0..4 {
        let flags = VIDEO_KEY | (turns << ROTATION_SHIFT);
        assert_eq!(video_turns(flags), turns);
        assert_eq!(video_turns(flags | VIDEO_HEVC), turns);
    }
    packet[1] |= 0x40;
    assert!(!valid_capture(Camera, &packet, true));
    packet[1] = 4;
    assert!(!valid_capture(Camera, &packet, false));
    packet[1] = 0;
    packet.resize(frame_limit(Camera) + 1, 0);
    assert!(!valid_capture(Camera, &packet, false));
}

#[tokio::test]
async fn api_token_opens_hardware_with_permission_and_public_shutdown_disconnects_it() {
    use plain_libs::tokio_tungstenite::{connect_async, tungstenite::Message};
    use plain_rs::{
        features::{services::sessions, sessions::token_key},
        infrastructure::protocols::websocket as crypto,
    };
    let dir = plain_libs::temporary::tempdir().unwrap();
    let server = crate::server::ContentServer::open(dir.path()).unwrap();
    let state = server.runtime_state();
    let fixture = crate::test_support::hardware_host(&state);
    let login = sessions::create(&state, "Hardware test".into()).unwrap();
    let key = token_key(&login.token).unwrap();
    let id = login.client_id;
    state
        .prefs
        .set(
            "api_permissions",
            plain_libs::serde_json::json!(["HARDWARE_SPEAKER"]),
        )
        .unwrap();
    let (cert, tls_key) = plain_libs::tls::generate_pem(&["localhost".into()]).unwrap();
    let (port, _) = server.start_public(0, 0, cert, tls_key).await.unwrap();
    let response = plain_libs::protocols::http_client::builder()
        .build()
        .unwrap()
        .post(format!("http://127.0.0.1:{port}/graphql"))
        .header("c-id", &id)
        .bearer_auth(&login.token)
        .header("content-type", "application/json")
        .body(plain_libs::serde_json::json!({
            "query": "mutation { startHardwareSession(type: SPEAKER) { id peerId } }"
        }).to_string())
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let result: plain_libs::serde_json::Value =
        plain_libs::serde_json::from_slice(&response.bytes().await.unwrap()).unwrap();
    let session = &result["data"]["startHardwareSession"];
    assert_eq!(session["peerId"], id, "{result}");
    let session_id = session["id"].as_str().unwrap();
    let (mut socket, _) = connect_async(format!("ws://127.0.0.1:{port}{PATH}?cid={id}"))
        .await
        .unwrap();
    let init = crypto::registration(&key, &id, PATH).unwrap();
    socket
        .send(Message::Binary(init.clone().into()))
        .await
        .unwrap();
    let ack = socket.next().await.unwrap().unwrap().into_data();
    let mut stream = crypto::acknowledge(&key, &id, PATH, &init, &ack).unwrap();
    let proof = stream.encode(session_id.as_bytes(), &key).unwrap();
    socket.send(Message::Binary(proof.into())).await.unwrap();
    let accepted = socket.next().await.unwrap().unwrap().into_data();
    assert_eq!(stream.decode(&accepted, &key).unwrap(), SPEAKER_FORMAT);
    let mut changes = state.hardware_sharing.subscribe();
    server.stop_public().await;
    let closed = tokio::time::timeout(Duration::from_secs(2), changes.recv())
        .await
        .expect("public shutdown left hardware streaming")
        .unwrap();
    assert_eq!(closed.id, session_id);
    assert!(matches!(closed.status, Status::Closed(_)));
    assert!(state.hardware_sharing.snapshot(None).is_empty());
    assert!(!*state.stop.borrow());
    fixture.abort();
    server.stop_core().await;
}
