#[derive(serde::Serialize, serde::Deserialize)]
pub enum Command {
    /// Consumed before starting the engine, never a mutable per-page setting.
    Initialize(Option<Box<wisp_core::Fingerprint>>),
    #[serde(skip)]
    Create(std::sync::Weak<Lease>),
    Count,
    Close,
    Navigate(String, Option<String>),
    OpenDocument {
        url: String,
        snapshot: String,
        required: Vec<String>,
    },
    Evaluate(String),
    Capture(String),
    WaitDom(String),
    Wait(String),
    ReadElement(String),
    // Expressions are constructed by the SDK from quoted locator data.
    Click(String),
    Press(String),
    Fill(String, String),
    RequestCount,
    Navigation,
    PageResult(String),
    Events,
    ClearHistory,
}
impl Command {
    /// A typed read is passive: only the document itself can initiate a replacement.
    pub fn read(url: String, snapshot: String, required: Vec<String>) -> Self {
        Self::OpenDocument {
            url,
            snapshot,
            required,
        }
    }
}

struct Notify(thread::Thread);
impl Wake for Notify {
    fn wake(self: Arc<Self>) {
        self.0.unpark()
    }
}
pub fn block<T>(task: impl Future<Output = T>) -> T {
    let mut task = std::pin::pin!(task);
    let waker = Waker::from(Arc::new(Notify(thread::current())));
    let mut cx = Context::from_waker(&waker);
    loop {
        match task.as_mut().poll(&mut cx) {
            Poll::Ready(v) => return v,
            Poll::Pending => thread::park(),
        }
    }
}

#[derive(serde::Serialize, serde::Deserialize)]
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
        let _span = encode_span();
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
