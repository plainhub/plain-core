use std::{
    pin::Pin,
    task::{Context, Poll},
};
pin_project! {
    #[derive(Debug)]
    pub struct WithTokioIo<I> {
        #[pin]
        inner: I,
    }
}
impl<I> tokio::io::AsyncRead for WithTokioIo<I>
where
    I: crate::hyper::rt::Read,
{
    fn poll_read(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        tbuf: &mut tokio::io::ReadBuf<'_>,
    ) -> Poll<Result<(), std::io::Error>> {
        let mut io = super::TokioIo::new(self.project().inner);
        tokio::io::AsyncRead::poll_read(Pin::new(&mut io), cx, tbuf)
    }
}
impl<I> tokio::io::AsyncWrite for WithTokioIo<I>
where
    I: crate::hyper::rt::Write,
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
impl<I> crate::hyper::rt::Write for WithTokioIo<I>
where
    I: crate::hyper::rt::Write,
{
    #[inline]
    fn poll_write(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &[u8],
    ) -> Poll<Result<usize, std::io::Error>> {
        self.project().inner.poll_write(cx, buf)
    }
    #[inline]
    fn poll_flush(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Result<(), std::io::Error>> {
        self.project().inner.poll_flush(cx)
    }
    #[inline]
    fn poll_shutdown(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
    ) -> Poll<Result<(), std::io::Error>> {
        self.project().inner.poll_shutdown(cx)
    }
    #[inline]
    fn is_write_vectored(&self) -> bool {
        self.inner.is_write_vectored()
    }
    #[inline]
    fn poll_write_vectored(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        bufs: &[std::io::IoSlice<'_>],
    ) -> Poll<Result<usize, std::io::Error>> {
        self.project().inner.poll_write_vectored(cx, bufs)
    }
}
impl<I> WithTokioIo<I> {
    pub fn new(inner: I) -> Self {
        Self { inner }
    }
    pub fn inner(&self) -> &I {
        &self.inner
    }
    pub fn inner_mut(&mut self) -> &mut I {
        &mut self.inner
    }
    pub fn into_inner(self) -> I {
        self.inner
    }
}
impl<I> crate::hyper::rt::Read for WithTokioIo<I>
where
    I: crate::hyper::rt::Read,
{
    #[inline]
    fn poll_read(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: crate::hyper::rt::ReadBufCursor<'_, '_>,
    ) -> Poll<Result<(), std::io::Error>> {
        self.project().inner.poll_read(cx, buf)
    }
}
