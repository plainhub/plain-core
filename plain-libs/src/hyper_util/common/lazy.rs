use std::pin::Pin;
use std::task::{Context, Poll};

pub(crate) trait Started: Future {
    fn started(&self) -> bool;
}

pub(crate) fn lazy<F: FnOnce() -> R, R: Future + Unpin>(
    func: F,
) -> impl Started<Output = R::Output> {
    Lazy::Init(Some(func))
}

enum Lazy<F, R> {
    Init(Option<F>),
    Running(R),
}

impl<F, R: Unpin> Unpin for Lazy<F, R> {}

impl<F: FnOnce() -> R, R: Future + Unpin> Started for Lazy<F, R> {
    fn started(&self) -> bool {
        !matches!(self, Self::Init(Some(_)))
    }
}

impl<F: FnOnce() -> R, R: Future + Unpin> Future for Lazy<F, R> {
    type Output = R::Output;

    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Self::Output> {
        let state = self.get_mut();
        if let Self::Init(func) = state {
            *state = Self::Running(func.take().expect("lazy initializer already consumed")());
        }
        let Self::Running(future) = state else {
            unreachable!()
        };
        Pin::new(future).poll(cx)
    }
}

#[cfg(test)]
#[path = "../../../../tests/plain-libs/unit/hyper_util/common/lazy.rs"]
mod tests;
