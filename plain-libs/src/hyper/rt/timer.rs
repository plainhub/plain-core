use std::{
    future::Future,
    pin::Pin,
    time::{Duration, Instant},
};
pub trait Timer {
    fn sleep(&self, duration: Duration) -> Pin<Box<dyn Sleep>>;
    fn sleep_until(&self, deadline: Instant) -> Pin<Box<dyn Sleep>>;
    fn now(&self) -> Instant {
        Instant::now()
    }
    fn reset(&self, sleep: &mut Pin<Box<dyn Sleep>>, new_deadline: Instant) {
        *sleep = self.sleep_until(new_deadline);
    }
}
pub trait Sleep: Send + Sync + Future<Output = ()> {
    fn reset(self: Pin<&mut Self>, _deadline: Instant) {}
}
