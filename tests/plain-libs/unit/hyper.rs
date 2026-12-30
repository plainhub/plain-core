use super::*;
#[tokio::test]
async fn http1_client_server_keep_body_bytes_headers_and_path() {
    use crate::http_body_util::{BodyExt, Full};
    use crate::hyper_util::rt::TokioIo;
    use bytes::Bytes;
    let (client, server) = tokio::io::duplex(4096);
    let server = tokio::spawn(async move {
        server::conn::http1::Builder::new()
            .serve_connection(
                TokioIo::new(server),
                service::service_fn(|request: Request<body::Incoming>| async move {
                    assert_eq!(request.uri().path(), "/resource");
                    assert_eq!(
                        request.into_body().collect().await.unwrap().to_bytes(),
                        b"request".as_slice()
                    );
                    Ok::<_, std::convert::Infallible>(
                        Response::builder()
                            .status(299)
                            .header("x-answer", "yes")
                            .body(Full::new(Bytes::from_static(b"response")))
                            .unwrap(),
                    )
                }),
            )
            .await
    });
    let (mut sender, connection) = client::conn::http1::handshake(TokioIo::new(client))
        .await
        .unwrap();
    let driver = tokio::spawn(connection);
    let request = Request::builder()
        .method(Method::POST)
        .uri("/resource")
        .header("host", "example.test")
        .body(Full::new(Bytes::from_static(b"request")))
        .unwrap();
    let response = sender.send_request(request).await.unwrap();
    assert_eq!(response.status().as_u16(), 299);
    assert_eq!(response.headers()["x-answer"], "yes");
    assert_eq!(
        response.into_body().collect().await.unwrap().to_bytes(),
        b"response".as_slice()
    );
    drop(sender);
    driver.abort();
    server.abort();
    let _ = driver.await;
    let _ = server.await;
}

#[test]
fn pinned_io_poll_forwards_pending_data_and_shutdown() {
    use super::common::task::now_or_never;
    use super::rt::{Read, ReadBuf, Write};
    use crate::hyper_util::rt::TokioIo;
    use std::future::poll_fn;
    use std::pin::Pin;

    let (a, b) = tokio::io::duplex(4);
    let mut tx = Box::pin(TokioIo::new(a));
    let mut rx = Box::pin(TokioIo::new(b));
    let mut data = [0; 4];
    let mut buf = ReadBuf::new(&mut data);
    let mut read = || {
        now_or_never(poll_fn(|cx| {
            Pin::new(&mut rx).poll_read(cx, buf.unfilled())
        }))
    };
    assert!(read().is_none());
    let written = now_or_never(poll_fn(|cx| Pin::new(&mut tx).poll_write(cx, b"abc")));
    assert_eq!(written.unwrap().unwrap(), 3);
    read().unwrap().unwrap();
    now_or_never(poll_fn(|cx| Pin::new(&mut tx).poll_shutdown(cx)))
        .unwrap()
        .unwrap();
    read().unwrap().unwrap();
    assert_eq!(buf.filled(), b"abc");
}

#[test]
fn read_cursor_preserves_initialized_bytes_and_zeroes_only_new_space() {
    let mut raw = [std::mem::MaybeUninit::uninit(); 6];
    let mut buf = rt::ReadBuf::uninit(&mut raw);
    let mut cursor = buf.unfilled();
    cursor.initialize_unfilled_to(4).copy_from_slice(b"abcd");
    cursor.put_slice(b"XY");
    assert_eq!(cursor.initialize_unfilled_to(4), b"cd\0\0");
    cursor.put_slice(b"");
    assert_eq!(cursor.remaining(), 4);
    cursor.put_slice(b"done");
    assert_eq!(buf.filled(), b"XYdone");
}

#[test]
fn upgrade_downcast_preserves_io_and_buffer_after_a_type_mismatch() {
    use crate::hyper_util::rt::TokioIo;
    let (io, _peer) = tokio::io::duplex(64);
    let buffered = bytes::Bytes::from_static(b"pre-read");
    let upgraded = super::upgrade::Upgraded::new(TokioIo::new(io), buffered.clone());
    let original = upgraded
        .downcast::<TokioIo<tokio::io::SimplexStream>>()
        .unwrap_err();
    let parts = original
        .downcast::<TokioIo<tokio::io::DuplexStream>>()
        .unwrap();
    assert_eq!(parts.read_buf, buffered);
    assert_eq!(parts.read_buf.as_ptr(), buffered.as_ptr());
}
