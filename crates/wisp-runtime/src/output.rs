//! Preserve owned types on the in-process path. Legacy and process transports
//! continue to use their existing JSON contract.
use super::*;

pub struct Pending(pub(super) NativePending);
impl Future for Pending {
    type Output = Reply;
    fn poll(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Reply> {
        Pin::new(&mut self.0)
            .poll(cx)
            .map(|r| r.and_then(Output::json))
    }
}
