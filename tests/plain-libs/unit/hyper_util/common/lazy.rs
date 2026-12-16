use super::*;
use std::{cell::Cell, future::poll_fn, task::Waker};

#[test]
fn connection_is_created_once_and_only_on_first_poll() {
    let calls = Cell::new(0);
    let mut connection = lazy(|| {
        calls.set(calls.get() + 1);
        let mut pending = true;
        poll_fn(move |_| {
            if std::mem::take(&mut pending) {
                Poll::Pending
            } else {
                Poll::Ready(42)
            }
        })
    });
    let mut cx = Context::from_waker(Waker::noop());
    assert!(!connection.started());
    assert_eq!(calls.get(), 0);
    assert_eq!(Pin::new(&mut connection).poll(&mut cx), Poll::Pending);
    assert!(connection.started());
    assert_eq!(Pin::new(&mut connection).poll(&mut cx), Poll::Ready(42));
    assert_eq!(calls.get(), 1);
}
