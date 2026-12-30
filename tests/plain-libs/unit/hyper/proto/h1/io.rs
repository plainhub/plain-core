use super::*;
use crate::hyper_util::rt::TokioIo;
use std::task::Waker;

#[test]
fn blocked_read_appends_only_initialized_bytes_and_retains_them_at_eof() {
    let (mut writer, reader) = tokio::io::duplex(16);
    let mut input = Buffered::<_, Bytes>::new(TokioIo::new(reader));
    let mut cx = Context::from_waker(Waker::noop());
    for fragment in [b"HTTP".as_slice(), b"/1.1"] {
        assert!(input.poll_read_from_io(&mut cx).is_pending());
        assert!(input.is_read_blocked());
        let sent = tokio::io::AsyncWrite::poll_write(Pin::new(&mut writer), &mut cx, fragment);
        assert!(matches!(sent, Poll::Ready(Ok(4))));
        assert!(matches!(
            input.poll_read_from_io(&mut cx),
            Poll::Ready(Ok(4))
        ));
        assert!(!input.is_read_blocked());
    }
    drop(writer);
    assert!(matches!(
        input.poll_read_from_io(&mut cx),
        Poll::Ready(Ok(0))
    ));
    assert_eq!(input.read_buf(), b"HTTP/1.1");
}
