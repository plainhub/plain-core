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
async fn stopping_public_http_disconnects_active_hardware_without_stopping_core() {
    use plain_libs::tokio_tungstenite::{connect_async, tungstenite::Message};
    use plain_rs::{
        features::{
            chat::enums::{DeviceType, PeerStatus},
            peers::pairing::security::login_chat_key,
            services::sessions,
            sessions::{SessionType, token_key},
        },
        infrastructure::{
            db::{
                DPeer,
                chat_store::{SaveMode, peers},
            },
            protocols::websocket as crypto,
        },
    };
    let dir = plain_libs::temporary::tempdir().unwrap();
    let server = crate::server::ContentServer::open(dir.path()).unwrap();
    let state = server.runtime_state();
    let mut login = sessions::create(&state, "Hardware test".into()).unwrap();
    login.r#type = SessionType::Login;
    state.db.session_save(&login).unwrap();
    let key = token_key(&login.token).unwrap();
    let id = login.client_id;
    let mut peer = DPeer::new(&id, "Desktop", "192.0.2.1", None, DeviceType::Computer);
    peer.status = PeerStatus::Paired;
    peer.key = login_chat_key(&key);
    peers::save(&state.db, &[peer], SaveMode::Insert).unwrap();
    state
        .prefs
        .set(
            "api_permissions",
            plain_libs::serde_json::json!(["HARDWARE_SPEAKER"]),
        )
        .unwrap();
    let (cert, tls_key) = plain_libs::tls::generate_pem(&["localhost".into()]).unwrap();
    let (port, _) = server.start_public(0, 0, cert, tls_key).await.unwrap();
    let session = state
        .hardware_sharing
        .start(id.clone(), HardwareType::Speaker)
        .unwrap();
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
    let proof = stream.encode(session.id.as_bytes(), &key).unwrap();
    socket.send(Message::Binary(proof.into())).await.unwrap();
    let accepted = socket.next().await.unwrap().unwrap().into_data();
    assert_eq!(stream.decode(&accepted, &key).unwrap(), SPEAKER_FORMAT);
    let mut changes = state.hardware_sharing.subscribe();
    server.stop_public().await;
    let closed = tokio::time::timeout(Duration::from_secs(2), changes.recv())
        .await
        .expect("public shutdown left hardware streaming")
        .unwrap();
    assert_eq!(closed.id, session.id);
    assert!(matches!(closed.status, Status::Closed(_)));
    assert!(state.hardware_sharing.snapshot(None).is_empty());
    assert!(!*state.stop.borrow());
    server.stop_core().await;
}
