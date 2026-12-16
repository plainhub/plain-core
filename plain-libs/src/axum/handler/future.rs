use crate::axum::response::Response;
use crate::axum_core::extract::Request;
use crate::tower::{Service, util::Oneshot};
use futures_util::future::Map;
use std::convert::Infallible;

pub type IntoServiceFuture<F> = Map<F, fn(Response) -> Result<Response, Infallible>>;
pub type LayeredFuture<S> = Map<
    Oneshot<S, Request>,
    fn(Result<<S as Service<Request>>::Response, <S as Service<Request>>::Error>) -> Response,
>;
