use std::mem::MaybeUninit;
use std::ops::DerefMut;
use std::pin::Pin;
use std::task::{Context, Poll};
pub trait Read {
    fn poll_read(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: ReadBufCursor<'_, '_>,
    ) -> Poll<Result<(), std::io::Error>>;
}
pub trait Write {
    fn poll_write(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &[u8],
    ) -> Poll<Result<usize, std::io::Error>>;
    fn poll_flush(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Result<(), std::io::Error>>;
    fn poll_shutdown(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
    ) -> Poll<Result<(), std::io::Error>>;
    fn is_write_vectored(&self) -> bool {
        false
    }
    fn poll_write_vectored(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        bufs: &[std::io::IoSlice<'_>],
    ) -> Poll<Result<usize, std::io::Error>> {
        let buf = bufs
            .iter()
            .find(|b| !b.is_empty())
            .map_or(&[][..], |b| &**b);
        self.poll_write(cx, buf)
    }
}
#[derive(Debug)]
pub struct ReadBuf<'data>(tokio::io::ReadBuf<'data>);

#[derive(Debug)]
pub struct ReadBufCursor<'cursor, 'data>(pub(crate) &'cursor mut tokio::io::ReadBuf<'data>);

impl<'data> ReadBuf<'data> {
    #[inline]
    pub fn new(raw: &'data mut [u8]) -> Self {
        Self(tokio::io::ReadBuf::new(raw))
    }
    #[inline]
    pub fn uninit(raw: &'data mut [MaybeUninit<u8>]) -> Self {
        Self(tokio::io::ReadBuf::uninit(raw))
    }
    #[inline]
    pub fn filled(&self) -> &[u8] {
        self.0.filled()
    }
    #[inline]
    pub fn unfilled(&mut self) -> ReadBufCursor<'_, 'data> {
        ReadBufCursor(&mut self.0)
    }
}

impl ReadBufCursor<'_, '_> {
    #[inline]
    pub fn remaining(&self) -> usize {
        self.0.remaining()
    }
    #[inline]
    pub fn put_slice(&mut self, src: &[u8]) {
        self.0.put_slice(src)
    }
    #[inline]
    pub fn initialize_unfilled_to(&mut self, n: usize) -> &mut [u8] {
        self.0.initialize_unfilled_to(n)
    }
}
macro_rules! deref_async_read {
    () => {
        fn poll_read(
            mut self: Pin<&mut Self>,
            cx: &mut Context<'_>,
            buf: ReadBufCursor<'_, '_>,
        ) -> Poll<std::io::Result<()>> {
            Pin::new(&mut **self).poll_read(cx, buf)
        }
    };
}
impl<T: ?Sized + Read + Unpin> Read for Box<T> {
    deref_async_read!();
}
impl<T: ?Sized + Read + Unpin> Read for &mut T {
    deref_async_read!();
}
impl<P> Read for Pin<P>
where
    P: DerefMut,
    P::Target: Read,
{
    fn poll_read(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: ReadBufCursor<'_, '_>,
    ) -> Poll<std::io::Result<()>> {
        self.as_deref_mut().poll_read(cx, buf)
    }
}
macro_rules! deref_async_write {
    () => {
        fn poll_write(
            mut self: Pin<&mut Self>,
            cx: &mut Context<'_>,
            buf: &[u8],
        ) -> Poll<std::io::Result<usize>> {
            Pin::new(&mut **self).poll_write(cx, buf)
        }
        fn poll_write_vectored(
            mut self: Pin<&mut Self>,
            cx: &mut Context<'_>,
            bufs: &[std::io::IoSlice<'_>],
        ) -> Poll<std::io::Result<usize>> {
            Pin::new(&mut **self).poll_write_vectored(cx, bufs)
        }
        fn is_write_vectored(&self) -> bool {
            (**self).is_write_vectored()
        }
        fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<std::io::Result<()>> {
            Pin::new(&mut **self).poll_flush(cx)
        }
        fn poll_shutdown(
            mut self: Pin<&mut Self>,
            cx: &mut Context<'_>,
        ) -> Poll<std::io::Result<()>> {
            Pin::new(&mut **self).poll_shutdown(cx)
        }
    };
}
impl<T: ?Sized + Write + Unpin> Write for Box<T> {
    deref_async_write!();
}
impl<T: ?Sized + Write + Unpin> Write for &mut T {
    deref_async_write!();
}
impl<P> Write for Pin<P>
where
    P: DerefMut,
    P::Target: Write,
{
    fn poll_write(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &[u8],
    ) -> Poll<std::io::Result<usize>> {
        self.as_deref_mut().poll_write(cx, buf)
    }
    fn poll_write_vectored(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        bufs: &[std::io::IoSlice<'_>],
    ) -> Poll<std::io::Result<usize>> {
        self.as_deref_mut().poll_write_vectored(cx, bufs)
    }
    fn is_write_vectored(&self) -> bool {
        (**self).is_write_vectored()
    }
    fn poll_flush(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        self.as_deref_mut().poll_flush(cx)
    }
    fn poll_shutdown(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        self.as_deref_mut().poll_shutdown(cx)
    }
}
