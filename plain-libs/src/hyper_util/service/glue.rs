use super::Oneshot;
#[derive(Debug, Copy, Clone)]
pub struct TowerToHyperService<S> {
    service: S,
}
impl<S> TowerToHyperService<S> {
    pub fn new(tower_service: S) -> Self {
        Self {
            service: tower_service,
        }
    }
}
impl<S, R> crate::hyper::service::Service<R> for TowerToHyperService<S>
where
    S: crate::tower::Service<R> + Clone,
{
    type Response = S::Response;
    type Error = S::Error;
    type Future = Oneshot<S, R>;
    fn call(&self, req: R) -> Self::Future {
        Oneshot::new(self.service.clone(), req)
    }
}
