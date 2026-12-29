use super::{WithHyperIo, WithTokioIo};
use std::pin::Pin;
use std::task::{Context, Poll, Waker};
use tokio::io::{AsyncRead, AsyncWriteExt, ReadBuf};

#[tokio::test]
async fn read_adapters_preserve_filled_bytes_through_pending_data_and_eof() {
    let (mut tx, rx) = tokio::io::duplex(8);
    let mut reader = WithTokioIo::new(WithHyperIo::new(rx));
    let mut data = [0; 8];
    let mut buf = ReadBuf::new(&mut data);
    buf.put_slice(b"xy");
    let mut cx = Context::from_waker(Waker::noop());
    let mut read = |buf: &mut ReadBuf<'_>| Pin::new(&mut reader).poll_read(&mut cx, buf);

    assert!(read(&mut buf).is_pending());
    assert_eq!(buf.filled(), b"xy");
    tx.write_all(b"abc").await.unwrap();
    assert!(matches!(read(&mut buf), Poll::Ready(Ok(()))));
    assert_eq!(buf.filled(), b"xyabc");
    tx.shutdown().await.unwrap();
    assert!(matches!(read(&mut buf), Poll::Ready(Ok(()))));
    assert_eq!(buf.filled(), b"xyabc");
}
