//! Preserve owned types on the in-process path. Legacy and process transports
//! continue to use their existing JSON contract.
use super::*;
use wisp_core::EventBatch;

pub enum Output {
    Json(Value),
    Read(Box<DocumentRead>),
    Document(Document),
    Navigation(Nav),
    Events(EventBatch),
    Status(PageResult),
}

impl Output {
    pub fn json(self) -> Reply {
        let _span = wisp_servo::perf::span("encode_us");
        match self {
            Self::Json(v) => return Ok(v),
            Self::Read(r) => serde_json::to_value(r),
            Self::Document(d) => serde_json::to_value(d),
            Self::Navigation(n) => serde_json::to_value(n),
            Self::Events(b) => serde_json::to_value(b),
            Self::Status(o) => serde_json::to_value(o),
        }
        .map_err(|e| Error::new(ErrorKind::Internal, e.to_string()))
    }
}
pub struct Pending(pub(super) NativePending);
impl Future for Pending {
    type Output = Reply;
    fn poll(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Reply> {
        Pin::new(&mut self.0)
            .poll(cx)
            .map(|r| r.and_then(Output::json))
    }
}
