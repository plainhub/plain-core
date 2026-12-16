use crate::tower::{ServiceExt, service_fn};
use std::{
    cell::Cell,
    marker::PhantomPinned,
    pin::Pin,
    task::{Context, Poll, Waker},
};

struct PendingOnce<'a> {
    address: Cell<*const Self>,
    drops: &'a Cell<usize>,
    _pin: PhantomPinned,
}

impl Future for PendingOnce<'_> {
    type Output = Result<(), ()>;

    fn poll(self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<Self::Output> {
        let address = &*self as *const Self;
        let previous = self.address.replace(address);
        if previous.is_null() {
            return Poll::Pending;
        }
        assert_eq!(previous, address);
        Poll::Ready(Ok(()))
    }
}

impl Drop for PendingOnce<'_> {
    fn drop(&mut self) {
        assert_eq!(self.address.get(), self as *const Self);
        self.drops.set(self.drops.get() + 1);
    }
}

#[test]
fn service_future_stays_pinned_until_completion_or_cancellation() {
    for complete in [true, false] {
        let drops = Cell::new(0);
        let service = service_fn(|()| PendingOnce {
            address: Cell::new(std::ptr::null()),
            drops: &drops,
            _pin: PhantomPinned,
        });
        let mut future = Box::pin(service.oneshot(()));
        let mut cx = Context::from_waker(Waker::noop());
        assert!(future.as_mut().poll(&mut cx).is_pending());
        assert_eq!(drops.get(), 0);
        if complete {
            assert_eq!(future.as_mut().poll(&mut cx), Poll::Ready(Ok(())));
            assert_eq!(drops.get(), 1);
        }
        drop(future);
        assert_eq!(drops.get(), 1);
    }
}
