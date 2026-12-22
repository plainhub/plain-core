pub mod conn;

use super::rt::{TokioExecutor, TokioTimer};
use conn::auto::Builder;
use std::sync::Arc;

pub(crate) fn tokio_builder() -> Arc<Builder<TokioExecutor>> {
    let mut builder = Builder::new(TokioExecutor::new());
    builder.http1().timer(TokioTimer::new());
    Arc::new(builder)
}
