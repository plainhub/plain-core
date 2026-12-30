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

#[tokio::test]
async fn reset_reuses_the_timer_and_changes_its_deadline() {
    use crate::hyper::rt::Timer;
    use std::time::{Duration, Instant};
    let timer = super::TokioTimer;
    let mut sleep = timer.sleep(Duration::from_secs(60));
    let ptr = std::ptr::from_ref(&*sleep);
    timer.reset(&mut sleep, Instant::now());
    assert!(std::ptr::addr_eq(ptr, &*sleep));
    tokio::time::timeout(Duration::from_secs(1), sleep)
        .await
        .unwrap();
}

#[test]
fn read_adapter_keeps_initialized_tail_and_does_not_publish_data_on_error() {
    use std::mem::MaybeUninit;
    let mut raw = [MaybeUninit::uninit(); 12];
    let mut buf = ReadBuf::uninit(&mut raw);
    buf.initialize_unfilled_to(6).copy_from_slice(b"abcdef");
    buf.set_filled(2);
    let mut reader = WithTokioIo::new(WithHyperIo::new(&b"XY"[..]));
    let mut cx = Context::from_waker(Waker::noop());
    assert!(matches!(
        Pin::new(&mut reader).poll_read(&mut cx, &mut buf),
        Poll::Ready(Ok(()))
    ));
    assert_eq!(buf.filled(), b"abXY");
    assert_eq!(buf.initialized(), b"abXYef");

    struct Failed;
    impl AsyncRead for Failed {
        fn poll_read(
            self: Pin<&mut Self>,
            _: &mut Context<'_>,
            _: &mut ReadBuf<'_>,
        ) -> Poll<std::io::Result<()>> {
            Poll::Ready(Err(std::io::ErrorKind::ConnectionReset.into()))
        }
    }
    let mut reader = WithTokioIo::new(WithHyperIo::new(Failed));
    assert!(
        matches!(Pin::new(&mut reader).poll_read(&mut cx,&mut buf),Poll::Ready(Err(e)) if e.kind()==std::io::ErrorKind::ConnectionReset)
    );
    assert_eq!(buf.filled(), b"abXY");
}
