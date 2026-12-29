use std::task::{Context, Poll};
pub(crate) fn yield_now(cx: &mut Context<'_>) -> Poll<std::convert::Infallible> {
    cx.waker().wake_by_ref();
    Poll::Pending
}
pub(crate) fn now_or_never<F: std::future::Future>(fut: F) -> Option<F::Output> {
    let mut cx = Context::from_waker(std::task::Waker::noop());
    tokio::pin!(fut);
    match fut.poll(&mut cx) {
        Poll::Ready(res) => Some(res),
        Poll::Pending => None,
    }
}
