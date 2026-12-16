use std::{
    future::Future,
    pin::Pin,
    task::{Context, Poll},
};
use wisp_core::Result;

#[must_use = "await or block; dropping a task cancels pending work"]
pub struct Task<T>(Pin<Box<dyn Future<Output = Result<T>> + Send>>);
impl<T: 'static> Task<T> {
    pub(crate) fn new(f: impl Future<Output = Result<T>> + Send + 'static) -> Self {
        Self(Box::pin(f))
    }
    pub(crate) fn map<U: 'static>(
        self,
        f: impl FnOnce(T) -> Result<U> + Send + 'static,
    ) -> Task<U> {
        Task::new(async move { f(self.await?) })
    }
    pub fn block(self) -> Result<T> {
        wisp_runtime::block(self)
    }
}
impl<T> Future for Task<T> {
    type Output = Result<T>;
    fn poll(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Self::Output> {
        self.0.as_mut().poll(cx)
    }
}
