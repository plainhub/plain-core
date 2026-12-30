use super::*;
#[test]
fn websocket_key_validation_preserves_strict_base64_rules() {
    let good = crate::http::Request::builder()
        .uri("/ws")
        .header("connection", "Upgrade")
        .header("upgrade", "websocket")
        .header("sec-websocket-version", "13")
        .header("sec-websocket-key", "dGhlIHNhbXBsZSBub25jZQ==")
        .body(())
        .unwrap();
    let response = handshake::server::create_response(&good).unwrap();
    assert_eq!(
        response.headers()["sec-websocket-accept"],
        "s3pPLMBiTxaQ9kYGzzhZRbK+xOo="
    );
    for key in [
        "dGhlIHNhbXBsZSBub25jZQ=",
        "dGhlIHNhbXBsZSBub25jZR==",
        "______________________==",
    ] {
        let mut request = good.clone();
        request.headers_mut().insert(
            "sec-websocket-key",
            crate::http::HeaderValue::from_str(key).unwrap(),
        );
        assert!(
            handshake::server::create_response(&request).is_err(),
            "{key}"
        );
    }
}
#[test]
fn server_rejects_unmasked_frames_and_invalid_utf8() {
    use std::io::Cursor;
    let mut socket = WebSocket::from_raw_socket(
        Cursor::new(vec![0x81, 1, b'x']),
        protocol::Role::Server,
        None,
    );
    assert!(matches!(socket.read(), Err(Error::Protocol(_))));
    let mut socket = WebSocket::from_raw_socket(
        Cursor::new(vec![0x81, 0x81, 0, 0, 0, 0, 0xff]),
        protocol::Role::Server,
        None,
    );
    assert!(socket.read().is_err());
}


#[test]
fn errors_preserve_status_text_from_conversions_and_exact_source_chains() {
    use std::error::Error as _;
    let error = Error::from(std::io::Error::new(std::io::ErrorKind::BrokenPipe, "generated disconnect"));
    assert_eq!(error.to_string(), "IO error: generated disconnect");
    assert_eq!(error.source().unwrap().downcast_ref::<std::io::Error>().unwrap().kind(), std::io::ErrorKind::BrokenPipe);
    let error = Error::Http(Box::new(crate::http::Response::builder().status(403).body(None).unwrap()));
    assert_eq!(error.to_string(), "HTTP error: 403 Forbidden");
    assert!(error.source().is_none());
    let error = Error::Tls(error::TlsError::InvalidDnsName);
    assert_eq!(error.to_string(), "TLS error: Invalid DNS name");
    assert!(error.source().unwrap().downcast_ref::<error::TlsError>().is_some());
    assert!(error.source().unwrap().source().is_none());
    let error = error::ProtocolError::from(crate::httparse::Error::Token);
    assert!(error.source().unwrap().downcast_ref::<crate::httparse::Error>().is_some());
    let error = error::CapacityError::MessageTooLong { size: 42, max_size: 7 };
    assert_eq!(error.to_string(), "Message too long: 42 > 7");
}

#[test]
fn ws_utf8_boundaries() {
    use crate::tungstenite::Utf8Bytes;
    for src in ["", "A", "中🦀"] {
        let raw = bytes::Bytes::copy_from_slice(src.as_bytes());
        let s = Utf8Bytes::try_from(raw.clone()).unwrap();
        assert_eq!(s.as_str(), src);
        if !src.is_empty() {
            assert_eq!(s.as_str().as_ptr(), raw.as_ptr());
        }
    }
    for invalid in [&[0x80][..], &[0xe4, 0xb8], &[0xed, 0xa0, 0x80]] {
        assert!(Utf8Bytes::try_from(bytes::Bytes::copy_from_slice(invalid)).is_err());
    }
}

#[test]
fn socket_split_multibyte_character_across_frames() {
    use crate::tungstenite::{Message, WebSocket, protocol::Role};
    let text = "x🦀中".as_bytes();
    for n in 1..text.len() {
        let mut data = vec![1, n as u8];
        data.extend_from_slice(&text[..n]);
        data.extend_from_slice(&[128, (text.len() - n) as u8]);
        data.extend_from_slice(&text[n..]);
        let mut socket =
            WebSocket::from_raw_socket(std::io::Cursor::new(data.clone()), Role::Client, None);
        assert!(matches!(socket.read(), Ok(Message::Text(s)) if s.as_str() == "x🦀中"));
        *data.last_mut().unwrap() = 0xff;
        let mut socket = WebSocket::from_raw_socket(std::io::Cursor::new(data), Role::Client, None);
        assert!(socket.read().is_err());
    }
}

#[test]
fn fragmented_text_accepts_empty_continuations_and_rejects_invalid_sequences() {
    use crate::tungstenite::{Error, Message, WebSocket, protocol::Role};
    let read = |frames: &[u8]| {
        WebSocket::from_raw_socket(std::io::Cursor::new(frames.to_vec()), Role::Client, None).read()
    };
    let frames = b"\x01\x01\xf0\x00\x00\x00\x01\x9f\x00\x01\xa6\x80\x04\x80\xe4\xb8\xad";
    assert_eq!(read(frames).unwrap(), Message::text("🦀中"));
    for frames in [
        &b"\x01\x01\xed\x80\x02\xa0\x80"[..],
        b"\x01\x02\xe4\xb8\x80\x01X",
        b"\x01\x01a\x80\x02\xc2\xc2",
    ] {
        assert!(matches!(read(frames), Err(Error::Utf8(e)) if e == "�"));
    }
    assert!(matches!(read(b"\x01\x01a\x80\x02\xe4\xb8"),
        Err(Error::Utf8(e)) if e == "incomplete string: Incomplete { buffer: [228, 184, 0, 0], buffer_len: 2 }"));
}

#[test]
#[ignore = "Requires PLAIN_LIBS_CODEGEN_RLIB and PLAIN_LIBS_CODEGEN_DEPS"]
fn websocket_text_inlines_shared_storage_validation() {
    use crate::codegen_test::{compile_probe, external_calls};
    let ir = compile_probe(
        r#"
use plain_libs::tungstenite::{Bytes, Utf8Bytes};
pub fn parse_ws_text(input: Bytes) -> Result<Utf8Bytes, std::str::Utf8Error> {
    Utf8Bytes::try_from(input)
}
"#,
    );
    let calls = external_calls(&ir, "parse_ws_text");
    assert!(
        !calls.iter().any(|line| line.contains("ByteStr")),
        "{calls:?}"
    );
}

#[test]
fn fragmented_messages_count_pending_utf8_and_binary_bytes_toward_the_limit() {
    use error::CapacityError;
    use protocol::{Role, WebSocketConfig};

    for (opcode, expected) in [
        (1, Message::text("🦀")),
        (2, Message::binary("🦀".as_bytes())),
    ] {
        let read = |limit| {
            let frames = vec![opcode, 2, 0xf0, 0x9f, 0x80, 2, 0xa6, 0x80];
            let config = WebSocketConfig::default().max_message_size(Some(limit));
            WebSocket::from_raw_socket(std::io::Cursor::new(frames), Role::Client, Some(config))
                .read()
        };
        assert_eq!(read(4).unwrap(), expected);
        assert!(matches!(
            read(3),
            Err(Error::Capacity(CapacityError::MessageTooLong {
                size: 4,
                max_size: 3
            }))
        ));
    }
}
