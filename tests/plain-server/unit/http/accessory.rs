use super::*;
use futures_util::{SinkExt, StreamExt};
use plain_libs::axum::routing::{get, post};
use plain_libs::protocols::websocket::WebSocketUpgrade;
use std::time::Duration;
use tokio::{
    io::{
        AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt, DuplexStream, ReadHalf, WriteHalf,
        duplex, split,
    },
    task::JoinHandle,
    time::timeout,
};

const LOCAL: &str = "706c6169-34cd-8678-9abc-0123456789cd";
const PEER: &str = "706c6169-73d9-8b2f-8e81-e41607c960a2";
const HELLO_JSON: &[u8] = br#"{"clientId":"706c6169-73d9-8b2f-8e81-e41607c960a2"}"#;
const HELLO: u8 = 1;
const HELLO_ACK: u8 = 2;
const OPEN: u8 = 0x10;
const DATA: u8 = 0x11;
const FIN: u8 = 0x12;
const ABORT: u8 = 0x13;
const CREDIT: u8 = 0x14;
const WINDOW: u32 = 128 * 1024;
const QUANTUM: u32 = 32 * 1024;

struct Frame {
    kind: u8,
    id: u32,
    payload: Vec<u8>,
}

impl Frame {
    async fn read(reader: &mut (impl AsyncRead + Unpin)) -> io::Result<Self> {
        let mut head = [0; 14];
        reader.read_exact(&mut head).await?;
        assert_eq!(&head[..5], b"PUSB\x01");
        let len = u32::from_le_bytes(head[10..].try_into().unwrap());
        assert!(len <= 64 * 1024);
        let mut payload = vec![0; len as usize];
        reader.read_exact(&mut payload).await?;
        Ok(Self {
            kind: head[5],
            id: u32::from_le_bytes(head[6..10].try_into().unwrap()),
            payload,
        })
    }

    async fn write(
        writer: &mut (impl AsyncWrite + Unpin),
        kind: u8,
        id: u32,
        payload: &[u8],
    ) -> io::Result<()> {
        let mut frame = b"PUSB\x01".to_vec();
        frame.push(kind);
        frame.extend_from_slice(&id.to_le_bytes());
        frame.extend_from_slice(&(payload.len() as u32).to_le_bytes());
        frame.extend_from_slice(payload);
        writer.write_all(&frame).await
    }
}
const GET: &[u8] = b"GET /health HTTP/1.1\r\nHost: plainapp-usb\r\nConnection: close\r\n\r\n";

struct Harness {
    reader: ReadHalf<DuplexStream>,
    writer: WriteHalf<DuplexStream>,
    stop: watch::Sender<bool>,
    server: JoinHandle<io::Result<()>>,
}

impl Harness {
    fn new(router: Router) -> Self {
        let (browser, usb) = duplex(4096);
        let (reader, writer) = split(browser);
        let (mut usb_in, mut usb_out) = split(usb);
        let (stop, mut signal) = watch::channel(false);
        let server = tokio::spawn(async move {
            tokio::select! {
                _ = signal.wait_for(|stopped| *stopped) => Ok(()),
                result = async {
                    let mut peer = usb::handshake(&mut usb_in, &mut usb_out, LOCAL, false).await?;
                    let router = public_usb_router(router);
                    loop {
                        let (link, _route, streams) = Link::new(LOCAL, &peer);
                        let Some(next) = drive(link, &mut usb_in, &mut usb_out, streams, router.clone(), None, true).await? else { return Ok(()) };
                        usb::acknowledge(&mut usb_out, LOCAL, &next).await?;
                        peer = next;
                    }

                } => result,
            }
        });
        Self {
            reader,
            writer,
            stop,
            server,
        }
    }

    async fn write(&mut self, kind: u8, id: u32, payload: &[u8]) {
        Frame::write(&mut self.writer, kind, id, payload)
            .await
            .unwrap();
    }

    async fn read(&mut self) -> Frame {
        timeout(Duration::from_secs(3), Frame::read(&mut self.reader))
            .await
            .expect("timed out reading USB frame")
            .unwrap()
    }

    async fn handshake(&mut self) {
        self.write(HELLO, 0, HELLO_JSON).await;
        let reply = self.read().await;
        assert_eq!((reply.kind, reply.id), (HELLO_ACK, 0));
        assert_eq!(
            plain_libs::serde_json::from_slice::<plain_libs::serde_json::Value>(&reply.payload)
                .unwrap()["clientId"],
            LOCAL
        );
        assert!(PEER > LOCAL);
    }

    async fn request(&mut self, id: u32, request: &[u8]) {
        self.write(OPEN, id, &[]).await;
        self.write(DATA, id, request).await;
        self.write(FIN, id, &[]).await;
    }

    async fn receive(&mut self, id: u32) -> Vec<u8> {
        let mut response = Vec::new();
        loop {
            let frame = self.read().await;
            assert_eq!(frame.id, id);
            match frame.kind {
                DATA => response.extend(frame.payload),
                FIN => return response,
                CREDIT => {}
                _ => panic!("unexpected frame {}", frame.kind),
            }
        }
    }
}

#[tokio::test]
async fn serves_the_existing_router_with_nonlocal_auth_and_health() {
    let directory = plain_libs::temporary::tempdir().unwrap();
    let core = crate::server::ContentServer::open(directory.path()).unwrap();
    let state = core.runtime_state();
    let token = state.token.clone();
    let (_stop, receiver) = watch::channel(false);
    let mut usb = Harness::new(crate::http::router::build_router(state, receiver));
    usb.handshake().await;
    usb.request(2, GET).await;
    let reply = usb.receive(2).await;
    assert!(
        reply.starts_with(b"HTTP/1.1 200 OK\r\n"),
        "{:?}",
        String::from_utf8_lossy(&reply)
    );
    let native = format!(
        "POST /graphql HTTP/1.1\r\nHost: plainapp-usb\r\nAuthorization: Bearer {token}\r\nContent-Length: 0\r\n\r\n"
    );
    usb.request(4, native.as_bytes()).await;
    assert!(usb.receive(4).await.starts_with(b"HTTP/1.1 403 Forbidden"));
    usb.stop.send(true).unwrap();
    usb.server.await.unwrap().unwrap();
    core.stop_core().await;
}

#[tokio::test]
async fn limits_ids_and_rejects_nonfixed_targets() {
    let mut usb = Harness::new(Router::new().route("/health", get(|| async { "ok" })));
    usb.handshake().await;
    usb.request(
        2,
        b"GET http://elsewhere.test/health HTTP/1.1\r\nHost: plainapp-usb\r\n\r\n",
    )
    .await;
    assert!(
        usb.receive(2)
            .await
            .starts_with(b"HTTP/1.1 400 Bad Request")
    );
    usb.request(
        4,
        b"CONNECT elsewhere.test:80 HTTP/1.1\r\nHost: plainapp-usb\r\n\r\n",
    )
    .await;
    assert!(
        usb.receive(4)
            .await
            .starts_with(b"HTTP/1.1 400 Bad Request")
    );
    for id in (6..=68).step_by(2) {
        usb.write(OPEN, id, &[]).await;
    }
    usb.write(OPEN, 70, &[]).await;
    let refused = usb.read().await;
    assert_eq!((refused.kind, refused.id), (ABORT, 70));
    usb.write(OPEN, 1, &[]).await;
    assert_eq!(
        usb.server.await.unwrap().unwrap_err().kind(),
        io::ErrorKind::InvalidData
    );
}

#[tokio::test]
async fn stalled_large_download_does_not_block_health() {
    let payload = vec![17u8; WINDOW as usize + 777];
    let router = Router::new()
        .route(
            "/download",
            get({
                let payload = payload.clone();
                move || async move { payload }
            }),
        )
        .route("/health", get(|| async { "ok" }));
    let mut usb = Harness::new(router);
    usb.handshake().await;
    usb.request(2, b"GET /download HTTP/1.1\r\nHost: plainapp-usb\r\n\r\n")
        .await;
    let mut data = Vec::new();
    while data.len() < WINDOW as usize {
        let frame = usb.read().await;
        assert_eq!((frame.kind, frame.id), (DATA, 2));
        data.extend(frame.payload);
    }
    assert_eq!(data.len(), WINDOW as usize);
    usb.request(4, GET).await;
    assert!(usb.receive(4).await.ends_with(b"ok"));
    usb.write(CREDIT, 2, &QUANTUM.to_le_bytes()).await;
    data.extend(usb.receive(2).await);
    let head = data.windows(4).position(|x| x == b"\r\n\r\n").unwrap() + 4;
    assert_eq!(&data[head..], &payload);
}

#[tokio::test]
async fn consumption_earns_credit_and_excess_aborts_only_the_stream() {
    let router = Router::new()
        .route(
            "/upload",
            post(|body: plain_libs::axum::body::Bytes| async move {
                assert_eq!(body.as_ref(), vec![7; QUANTUM as usize * 2]);
                "uploaded"
            }),
        )
        .route("/health", get(|| async { "ok" }));
    let mut usb = Harness::new(router);
    usb.handshake().await;
    usb.write(OPEN, 2, &[]).await;
    let mut request = format!(
        "POST /upload HTTP/1.1\r\nHost: plainapp-usb\r\nContent-Length: {}\r\n\r\n",
        2 * QUANTUM
    )
    .into_bytes();
    request.resize(request.len() + QUANTUM as usize, 7);
    usb.write(DATA, 2, &request).await;
    let credit = usb.read().await;
    assert_eq!(
        (credit.kind, credit.id, credit.payload),
        (CREDIT, 2, QUANTUM.to_le_bytes().to_vec())
    );
    usb.write(DATA, 2, &vec![7; QUANTUM as usize]).await;
    usb.write(FIN, 2, &[]).await;
    assert!(usb.receive(2).await.ends_with(b"uploaded"));

    usb.write(OPEN, 4, &[]).await;
    usb.write(CREDIT, 4, &1u32.to_le_bytes()).await;
    let excessive = usb.read().await;
    assert_eq!((excessive.kind, excessive.id), (ABORT, 4));
    usb.write(DATA, 4, GET).await;
    usb.request(6, GET).await;
    assert!(usb.receive(6).await.ends_with(b"ok"));
}

#[tokio::test]
async fn closes_ordinary_http_after_one_request_even_if_client_pipelines() {
    let mut usb = Harness::new(Router::new().route("/health", get(|| async { "ok" })));
    usb.handshake().await;
    usb.write(OPEN, 2, &[]).await;
    usb.write(
        DATA,
        2,
        b"GET /health HTTP/1.1\r\nHost: plainapp-usb\r\n\r\nGET /health HTTP/1.1\r\nHost: plainapp-usb\r\n\r\n",
    )
    .await;
    let reply = String::from_utf8(usb.receive(2).await).unwrap();
    assert_eq!(reply.matches("HTTP/1.1 200 OK").count(), 1, "{reply}");
    assert!(
        reply
            .to_ascii_lowercase()
            .contains("\r\nconnection: close\r\n"),
        "{reply}"
    );
}

#[tokio::test]
async fn websocket_upgrade_and_frames_use_standard_wire_bytes() {
    let ws = Router::new().route(
        "/socket",
        get(|upgrade: WebSocketUpgrade| async move {
            upgrade.on_upgrade(|mut socket| async move {
                if let Some(Ok(message)) = socket.next().await {
                    let _ = socket.send(message).await;
                }
            })
        }),
    );
    let mut usb = Harness::new(ws);
    usb.handshake().await;
    usb.write(OPEN, 2, &[]).await;
    usb.write(DATA, 2, b"GET /socket HTTP/1.1\r\nHost: plainapp-usb\r\nConnection: Upgrade\r\nUpgrade: websocket\r\nSec-WebSocket-Version: 13\r\nSec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\n\r\n").await;
    let reply = usb.read().await;
    assert_eq!((reply.kind, reply.id), (DATA, 2));
    assert!(
        reply
            .payload
            .starts_with(b"HTTP/1.1 101 Switching Protocols")
    );
    let headers = std::str::from_utf8(&reply.payload).unwrap();
    let header = |name: &str| {
        headers
            .lines()
            .filter_map(|line| line.split_once(':'))
            .find_map(|(key, value)| key.eq_ignore_ascii_case(name).then(|| value.trim()))
    };
    assert!(
        header("connection").is_some_and(|value| value.eq_ignore_ascii_case("upgrade")),
        "{headers}"
    );
    assert!(
        header("upgrade").is_some_and(|value| value.eq_ignore_ascii_case("websocket")),
        "{headers}"
    );
    assert_eq!(
        header("sec-websocket-accept"),
        Some("s3pPLMBiTxaQ9kYGzzhZRbK+xOo=")
    );
    usb.write(DATA, 2, &[0x81, 0x82, 1, 2, 3, 4, b'o' ^ 1, b'k' ^ 2])
        .await;
    let reply = usb.read().await;
    assert_eq!(
        (reply.kind, reply.id, reply.payload),
        (DATA, 2, b"\x81\x02ok".to_vec())
    );
}

#[tokio::test]
async fn rejects_legacy_and_malformed_headers_before_waiting_for_payload() {
    for bytes in [
        b"OLD!\x01\x01\x00\x00\x00\x00\x00\x00\x00\x00",
        b"PUSB\x02\x01\x00\x00\x00\x00\x01\x00\x00\x00",
        b"PUSB\x01\x11\x02\x00\x00\x00\x01\x00\x01\x00",
    ] {
        let mut usb = Harness::new(Router::new());
        usb.writer.write_all(bytes).await.unwrap();
        assert_eq!(
            usb.server.await.unwrap().unwrap_err().kind(),
            io::ErrorKind::InvalidData
        );
    }
}

#[tokio::test]
async fn stream_parity_is_derived_from_ids_and_not_from_the_usb_role() {
    let mut usb = Harness::new(Router::new().route("/health", get(|| async { "ok" })));
    usb.write(
        HELLO,
        0,
        br#"{"clientId":"706c6169-12ab-8345-9cde-0123456789ab"}"#,
    )
    .await;
    let ack = usb.read().await;
    assert_eq!((ack.kind, ack.id), (HELLO_ACK, 0));
    usb.request(1, GET).await;
    assert!(usb.receive(1).await.ends_with(b"ok"));

    for hello in [
        b"{}".as_slice(),
        br#"{"clientId":"706c6169-12ab-4345-9cde-0123456789ab"}"#,
        br#"{"clientId":"706c6169-34cd-8678-9abc-0123456789cd"}"#,
    ] {
        let mut usb = Harness::new(Router::new());
        usb.write(HELLO, 0, hello).await;
        assert_eq!(
            usb.server.await.unwrap().unwrap_err().kind(),
            io::ErrorKind::InvalidData
        );
    }
}

#[tokio::test]
async fn shared_mux_drains_both_directions_at_once() {
    let (left, right) = duplex(256);
    let (left_in, left_out) = split(left);
    let (right_in, right_out) = split(right);
    let (left_link, left_route, _left_incoming) = Link::new(LOCAL, PEER);
    let (right_link, _right_route, mut right_incoming) = Link::new(PEER, LOCAL);
    let left_io = tokio::spawn(left_link.run(left_in, left_out, false));
    let right_io = tokio::spawn(right_link.run(right_in, right_out, false));
    let (left, right) = tokio::join!(left_route.open(), right_incoming.recv());
    let mut left = left.unwrap();
    let mut right = right.unwrap();
    let a = vec![b'A'; 64 * 1024];
    let b = vec![b'B'; 64 * 1024];
    let (left_received, right_received) = timeout(Duration::from_secs(3), async {
        let mut left_reply = vec![0; b.len()];
        let mut right_reply = vec![0; a.len()];
        let (left_result, right_result) = tokio::join!(
            async {
                left.write_all(&a).await?;
                left.read_exact(&mut left_reply).await
            },
            async {
                right.write_all(&b).await?;
                right.read_exact(&mut right_reply).await
            }
        );
        left_result.unwrap();
        right_result.unwrap();
        (left_reply, right_reply)
    })
    .await
    .expect("both ends must read while a full frame is being written");
    assert_eq!(left_received, b);
    assert_eq!(right_received, a);
    left_io.abort();
    right_io.abort();
}

#[tokio::test]
async fn fresh_hello_on_the_same_cable_drops_the_prior_streams() {
    let router = Router::new()
        .route("/wait", get(|| std::future::pending::<&'static str>()))
        .route("/health", get(|| async { "ok" }));
    let mut usb = Harness::new(router);
    usb.handshake().await;
    usb.request(2, b"GET /wait HTTP/1.1\r\nHost: plainapp-usb\r\n\r\n")
        .await;
    usb.handshake().await;
    usb.request(2, GET).await;
    assert!(usb.receive(2).await.ends_with(b"ok"));
}

#[tokio::test]
async fn native_stream_fin_drains_but_abort_discards_buffered_bytes() {
    let (local, peer) = duplex(4096);
    let (read, write) = split(local);
    let (mut peer_read, mut peer_write) = split(peer);
    let (link, _route, mut incoming) = Link::new(LOCAL, PEER);
    let task = tokio::spawn(link.run(read, write, false));
    timeout(Duration::from_secs(3), async {
        Frame::write(&mut peer_write, OPEN, 2, &[]).await.unwrap();
        let mut graceful = incoming.recv().await.unwrap();
        let mut closed = graceful.closed();
        graceful.shutdown().await.unwrap();
        assert_eq!(Frame::read(&mut peer_read).await.unwrap().kind, FIN);

        Frame::write(&mut peer_write, DATA, 2, b"finished")
            .await
            .unwrap();
        Frame::write(&mut peer_write, FIN, 2, &[]).await.unwrap();
        Frame::write(&mut peer_write, OPEN, 4, &[]).await.unwrap();
        let mut cancelled = incoming.recv().await.unwrap();
        assert!(
            !closed.has_changed().unwrap(),
            "FIN must retain unread bytes"
        );
        let mut received = Vec::new();
        graceful.read_to_end(&mut received).await.unwrap();
        assert_eq!(&received, b"finished");
        assert!(
            closed.changed().await.is_err(),
            "normal drain frees the stream"
        );

        Frame::write(&mut peer_write, DATA, 4, b"discard")
            .await
            .unwrap();
        Frame::write(&mut peer_write, ABORT, 4, &[]).await.unwrap();
        Frame::write(&mut peer_write, OPEN, 6, &[]).await.unwrap();
        let _next = incoming.recv().await.unwrap();
        let mut received = Vec::new();
        assert_eq!(
            cancelled
                .read_to_end(&mut received)
                .await
                .unwrap_err()
                .kind(),
            io::ErrorKind::ConnectionAborted
        );
        assert!(received.is_empty());
    })
    .await
    .unwrap();
    task.abort();
}

#[tokio::test(start_paused = true)]
async fn http1_header_timeout_expires_only_incomplete_accessory_headers() {
    let (mut client, stream) = duplex(4096);
    let server = tokio::spawn(serve_http(stream, Router::new()));
    client.write_all(b"GET / HTTP/1.1\r\nHost: ").await.unwrap();
    let started = tokio::time::Instant::now();
    let error = timeout(Duration::from_secs(31), server)
        .await
        .expect("incomplete header should expire")
        .unwrap()
        .unwrap_err();
    assert!(
        error
            .get_ref()
            .unwrap()
            .downcast_ref::<plain_libs::hyper::Error>()
            .unwrap()
            .is_timeout()
    );
    assert!(started.elapsed() >= Duration::from_secs(30));
}

#[tokio::test(start_paused = true)]
async fn http1_header_timeout_does_not_limit_accessory_body_reads() {
    let (mut client, stream) = duplex(4096);
    let router = Router::new().route("/", post(|body: String| async move { body }));
    let server = tokio::spawn(serve_http(stream, router));
    client
        .write_all(b"POST / HTTP/1.1\r\nHost: localhost\r\nContent-Length: 2\r\nConnection: close\r\n\r\nO")
        .await
        .unwrap();
    tokio::task::yield_now().await;
    tokio::time::advance(Duration::from_secs(31)).await;
    client.write_all(b"K").await.unwrap();
    let mut response = String::new();
    client.read_to_string(&mut response).await.unwrap();
    server.await.unwrap().unwrap();
    assert!(response.starts_with("HTTP/1.1 200"));
    assert!(response.ends_with("\r\n\r\nOK"));
}

#[tokio::test(start_paused = true)]
async fn http1_keep_alive_expires_normally_only_between_requests() {
    for (requests, partial) in [(0, false), (2, true), (2, false)] {
        let (mut client, stream) = duplex(4096);
        let router = Router::new().route("/", get(|| async { "OK" }));
        let server = tokio::spawn(serve_http(stream, router));
        for _ in 0..requests {
            client
                .write_all(b"GET / HTTP/1.1\r\nHost: localhost\r\n\r\n")
                .await
                .unwrap();
            let mut response = Vec::new();
            while !response.ends_with(b"\r\n\r\nOK") {
                response.push(client.read_u8().await.unwrap());
            }
            assert!(response.starts_with(b"HTTP/1.1 200"));
            tokio::time::advance(Duration::from_secs(1)).await;
        }
        if partial {
            client.write_all(b"GET / HTTP/1.1\r\nHost: ").await.unwrap();
        }
        let result = timeout(Duration::from_secs(31), server)
            .await
            .unwrap()
            .unwrap();
        if requests == 0 || partial {
            let error = result.unwrap_err();
            assert!(
                error
                    .get_ref()
                    .unwrap()
                    .downcast_ref::<plain_libs::hyper::Error>()
                    .unwrap()
                    .is_timeout()
            );
        } else {
            result.expect("idle keep-alive must close successfully");
        }
        assert_eq!(client.read(&mut [0]).await.unwrap(), 0);
    }
}
