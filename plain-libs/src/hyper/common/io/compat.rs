use std::pin::Pin;
use std::task::{Context, Poll};
pin_project! {
    #[derive(Debug)]
    pub(crate) struct Compat<T> {
        #[pin]
        inner: T,
    }
}
impl<T> Compat<T> {
    pub(crate) fn new(io: T) -> Self {
        Self { inner: io }
    }
}
impl<T> tokio::io::AsyncRead for Compat<T>
where
    T: crate::hyper::rt::Read,
{
    fn poll_read(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        tbuf: &mut tokio::io::ReadBuf<'_>,
    ) -> Poll<Result<(), std::io::Error>> {
        let init = tbuf.initialized().len();
        let filled = tbuf.filled().len();
        let (new_init, new_filled) = unsafe {
            let mut buf = crate::hyper::rt::ReadBuf::uninit(tbuf.inner_mut());
            buf.set_init(init);
            buf.set_filled(filled);
            match crate::hyper::rt::Read::poll_read(self.project().inner, cx, buf.unfilled()) {
                Poll::Ready(Ok(())) => (buf.init_len(), buf.len()),
                other => return other,
            }
        };
        let n_init = new_init - init;
        unsafe {
            tbuf.assume_init(n_init);
            tbuf.set_filled(new_filled);
        }
        Poll::Ready(Ok(()))
    }
}
impl<T> tokio::io::AsyncWrite for Compat<T>
where
    T: crate::hyper::rt::Write,
{
    fn poll_write(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &[u8],
    ) -> Poll<Result<usize, std::io::Error>> {
        crate::hyper::rt::Write::poll_write(self.project().inner, cx, buf)
    }
    fn poll_flush(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Result<(), std::io::Error>> {
        crate::hyper::rt::Write::poll_flush(self.project().inner, cx)
    }
    fn poll_shutdown(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
    ) -> Poll<Result<(), std::io::Error>> {
        crate::hyper::rt::Write::poll_shutdown(self.project().inner, cx)
    }
    fn is_write_vectored(&self) -> bool {
        crate::hyper::rt::Write::is_write_vectored(&self.inner)
    }
    fn poll_write_vectored(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        bufs: &[std::io::IoSlice<'_>],
    ) -> Poll<Result<usize, std::io::Error>> {
        crate::hyper::rt::Write::poll_write_vectored(self.project().inner, cx, bufs)
    }
}
