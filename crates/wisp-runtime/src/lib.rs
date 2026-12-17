//! One owner thread for Servo. Commands carry their own deadline and reply channel.
mod context;
mod output;
mod owner;
pub use context::worker;
pub use output::{Output, Pending};
use serde_json::Value;
use std::{
    collections::HashMap,
    future::Future,
    pin::Pin,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    task::{Context, Poll, Wake, Waker},
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};
use tokio::sync::oneshot;
use url::Url;
use wisp_core::{
    Config, Document, DocumentRead, Error, ErrorKind, Nav, PageId, PageResult, Result,
};
use wisp_servo::perf;
use wisp_servo::{Host, NAVIGATION_CHANGED, Tab};

/// The owner stores only weak leases. A cancelled Create cannot orphan a WebView.
pub struct Lease(mpsc::SyncSender<()>);
impl Drop for Lease {
    fn drop(&mut self) {
        let _ = self.0.try_send(());
    }
}
struct Entry {
    activity: wisp_servo::Activity,
    lease: std::sync::Weak<Lease>,
    tab: Option<Tab>,
    interrupted_read: bool,
    invalid: bool,
}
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
type Reply = Result<Value>;
struct Job {
    queued: Option<Instant>,
    page: PageId,
    cmd: Command,
    deadline: Instant,
    cancel: Arc<AtomicBool>,
    reply: oneshot::Sender<Result<Output>>,
}
pub struct NativePending {
    completed: bool,
    rx: oneshot::Receiver<Result<Output>>,
    cancel: Arc<AtomicBool>,
    wake: mpsc::SyncSender<()>,
}
impl Future for NativePending {
    type Output = Result<Output>;
    fn poll(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Self::Output> {
        let result = Pin::new(&mut self.rx).poll(cx);
        self.completed = result.is_ready();
        result.map(|r| r.unwrap_or_else(|_| Err(closed())))
    }
}
impl Drop for NativePending {
    fn drop(&mut self) {
        if self.completed {
            return;
        }
        self.cancel.store(true, Ordering::Release);
        let _ = self.wake.try_send(());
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
fn closed() -> Error {
    Error::new(ErrorKind::Closed, "browser or page closed")
}
fn engine(kind: ErrorKind) -> impl FnOnce(String) -> Error {
    move |e| {
        Error::new(
            if e == "Servo backend disconnected" {
                ErrorKind::Closed
            } else if e == NAVIGATION_CHANGED {
                ErrorKind::Navigate
            } else if e == "cancelled" {
                ErrorKind::Cancelled
            } else if e.starts_with("timeout:") {
                ErrorKind::Timeout
            } else {
                kind
            },
            e,
        )
    }
}
static ACTIVE: AtomicBool = AtomicBool::new(false);
struct Guard;
impl Drop for Guard {
    fn drop(&mut self) {
        ACTIVE.store(false, Ordering::Release);
    }
}
struct Inner {
    trace: bool,
    profile: Option<Box<wisp_core::Fingerprint>>,
    tx: Option<mpsc::SyncSender<Job>>,
    wake: mpsc::SyncSender<()>,
    join: Option<JoinHandle<()>>,
    config: Config,
}
impl Drop for Inner {
    fn drop(&mut self) {
        self.tx.take();
        let _ = self.wake.try_send(());
        if let Some(join) = self.join.take() {
            let _ = join.join();
        }
    }
}
#[derive(Clone)]
pub struct Runtime(Arc<Inner>);
impl Runtime {
    pub fn start(config: Config) -> Result<Self> {
        Self::start_with_profile(config, None)
    }
    pub fn start_with_profile(
        config: Config,
        profile: Option<Box<wisp_core::Fingerprint>>,
    ) -> Result<Self> {
        if let Some(p) = &profile {
            wisp_servo::validate_profile(p, config).map_err(engine(ErrorKind::Invalid))?;
        }
        let init = Command::Initialize(profile.clone());
        if config.timeout.is_zero()
            || config.timeout > Duration::from_secs(3600)
            || !(1..=8192).contains(&config.width)
            || !(1..=8192).contains(&config.height)
        {
            return Err(Error::new(
                ErrorKind::Invalid,
                "invalid timeout or viewport",
            ));
        }
        if ACTIVE.swap(true, Ordering::AcqRel) {
            return Err(Error::new(
                ErrorKind::Busy,
                "one Servo owner per process; use new_page",
            ));
        }
        let guard = Guard;
        let (tx, rx) = mpsc::sync_channel::<Job>(256);
        let (start, ready) = mpsc::sync_channel(1);
        let join = thread::Builder::new()
            .name("wisp-servo".into())
            .stack_size(8 << 20)
            .spawn(move || {
                let _guard = guard;
                let Command::Initialize(profile) = init else {
                    unreachable!()
                };
                let host = match Host::start_with_profile(profile.as_deref()) {
                    Ok(host) => host,
                    Err(message) => {
                        let _ = start.send(Err(Error::new(ErrorKind::Closed, message)));
                        return;
                    }
                };
                if start.send(Ok(host.notifier())).is_ok() {
                    owner::serve(&host, config, rx);
                }
            })
            .map_err(|e| Error::new(ErrorKind::Internal, e.to_string()))?;
        let wake = ready
            .recv_timeout(config.timeout)
            .map_err(|e| Error::new(ErrorKind::Internal, format!("Servo initialization: {e}")))??;
        Ok(Self(Arc::new(Inner {
            trace: std::env::var_os("WISP_PERF_TRACE").is_some(),
            profile,
            tx: Some(tx),
            wake,
            join: Some(join),
            config,
        })))
    }
    pub fn lease(&self) -> Arc<Lease> {
        Arc::new(Lease(self.0.wake.clone()))
    }
    pub fn timeout(&self) -> Duration {
        self.0.config.timeout
    }
    pub fn send(&self, page: PageId, cmd: Command, timeout: Duration) -> Pending {
        Pending(self.send_native(page, cmd, timeout))
    }
    pub fn send_native(&self, page: PageId, cmd: Command, timeout: Duration) -> NativePending {
        let (reply, rx) = oneshot::channel();
        let cancel = Arc::new(AtomicBool::new(false));
        let deadline = Instant::now() + timeout.min(Duration::from_secs(3600));
        let job = Job {
            queued: self.0.trace.then(Instant::now),
            page,
            cmd,
            deadline,
            cancel: cancel.clone(),
            reply,
        };
        match self.0.tx.as_ref().unwrap().try_send(job) {
            Ok(()) => {
                let _ = self.0.wake.try_send(());
            }
            Err(mpsc::TrySendError::Full(job)) => {
                let _ = job
                    .reply
                    .send(Err(Error::new(ErrorKind::Busy, "queue full")));
            }
            Err(mpsc::TrySendError::Disconnected(job)) => {
                let _ = job.reply.send(Err(closed()));
            }
        }
        NativePending {
            completed: false,
            rx,
            cancel,
            wake: self.0.wake.clone(),
        }
    }
}

async fn dispatch(
    host: &Host,
    entry: &mut Entry,
    config: Config,
    cmd: Command,
    end: Instant,
) -> Result<Output> {
    if host.cancelled() {
        return Err(Error::new(ErrorKind::Cancelled, "cancelled"));
    }
    let target =
        if let Command::Navigate(ref raw, _) | Command::OpenDocument { url: ref raw, .. } = cmd {
            let url = Url::parse(raw).map_err(|e| Error::new(ErrorKind::Invalid, e.to_string()))?;
            if !matches!(url.scheme(), "http" | "https") {
                return Err(Error::new(ErrorKind::Invalid, "HTTP(S) URL required"));
            }
            if !host.permits(&url) {
                return Err(Error::new(
                    ErrorKind::Invalid,
                    "fixture requires HTTP IPv4 loopback",
                ));
            }
            Some(url)
        } else {
            None
        };
    // A prior read can return a terminal result before an in-flight document
    // commits. Never let its late Complete satisfy another explicit open.
    if target.is_some() && entry.interrupted_read {
        if entry.tab.as_ref().is_some_and(Tab::pending_document) {
            entry.tab = None;
        }
        entry.interrupted_read = false;
    }
    let implicit_blank = target.is_none() && entry.tab.is_none();
    let commit_epoch = target
        .as_ref()
        .map(|_| entry.tab.as_ref().map_or(0, Tab::history_epoch));
    let navigation = perf::span("navigation_elapsed_us");
    let previous = if let Some(tab) = entry.tab.as_ref() {
        target.map(|url| {
            let prev = tab.completed();
            tab.load(url);
            prev
        })
    } else {
        let initial = target.unwrap_or_else(|| Url::parse("about:blank").unwrap());
        entry.tab = Some(
            host.create_scheduled(initial, config.width, config.height, entry.activity.clone())
                .map_err(engine(ErrorKind::Internal))?,
        );
        Some(0)
    };
    let tab = entry.tab.as_ref().ok_or_else(closed)?;
    if let Some(previous) = previous
        && let Err(e) = tab
            .until_async(host, end, "navigate", || {
                (tab.completed() > previous).then_some(())
            })
            .await
    {
        // A cancelled first read invalidates only its provisional blank view.
        // A real navigation still invalidates the handle on failure: never
        // let a late completion satisfy a later request.
        if implicit_blank {
            entry.tab = None;
        } else {
            entry.invalid = true;
        }
        return Err(engine(ErrorKind::Navigate)(e));
    }
    if let Some(epoch) = commit_epoch
        && let Err(e) = tab.await_commit(host, epoch, end).await
    {
        entry.invalid = true;
        return Err(engine(ErrorKind::Navigate)(e));
    }
    drop(navigation);
    let eval = async |s: &str| {
        tab.json_async::<Value>(host, end, s)
            .await
            .map_err(engine(ErrorKind::Eval))
    };
    let follow_navigation = matches!(cmd, Command::Wait(_) | Command::WaitDom(_));
    let observe = matches!(cmd, Command::WaitDom(_));
    let wait = async |s: &str, predicate: bool| -> Result<Value> {
        let mut delay = Duration::from_millis(4);
        loop {
            if host.cancelled() {
                return Err(Error::new(ErrorKind::Cancelled, "cancelled"));
            }
            if Instant::now() >= end {
                return Err(Error::new(ErrorKind::Timeout, "condition unmet"));
            }
            let revision = tab.revision();
            let v = if predicate {
                match tab.condition(host, end, s, observe).await {
                    Ok(ok) => Value::Bool(ok),
                    Err(e) if follow_navigation && e == NAVIGATION_CHANGED => {
                        tab.document_settled(host, end)
                            .await
                            .map_err(engine(ErrorKind::Navigate))?;
                        continue;
                    }
                    Err(e) => return Err(engine(ErrorKind::Eval)(e)),
                }
            } else {
                eval(s).await?
            };
            if !v.is_null() && v != false {
                return Ok(v);
            }
            if observe {
                delay = Duration::from_millis(4);
            }
            tab.changed_or_timer(host, revision, end.min(Instant::now() + delay))
                .await
                .map_err(engine(ErrorKind::Eval))?;
            delay = (delay * 2).min(Duration::from_millis(if follow_navigation {
                32
            } else {
                10
            }));
        }
    };
    let classify = async |snapshot: &str| -> Result<Output> {
        let read = read_document(tab, host, end, snapshot, &[]).await?;
        Ok(Output::Status(read.outcome))
    };
    let click = async |target: &str| -> Result<()> {
        let script = format!(
            r#"(()=>{{
            const e={target};
            if(!e?.isConnected || e.matches(':disabled') || e.closest('[aria-disabled=true],[inert]')) return null;
            if(e.ownerDocument.defaultView.getComputedStyle(e).visibility!=='visible') return null;
            for(let p=e;p;p=p.parentElement) if(p.ownerDocument.defaultView.getComputedStyle(p).opacity==='0')return null;
            e.scrollIntoView({{block:'center',inline:'center'}});
            const r=e.getBoundingClientRect();
            let x=r.x+r.width/2, y=r.y+r.height/2;
            if(!r.width||!r.height)return null;
            let node=e;
            for(;;) {{
                const tree=node.getRootNode();
                const hit=tree.elementFromPoint?.(x,y);
                if(hit!==undefined && !node.contains(hit))return null;
                if(tree.host) {{node=tree.host;continue;}}
                if(tree===document)break;
                node=tree.defaultView?.frameElement;
                if(!node)return null;
                const box=node.getBoundingClientRect();
                x+=box.x+node.clientLeft;y+=box.y+node.clientTop;
            }}
            return [x,y]
        }})()"#
        );
        let coords = wait(&script, false).await?;
        let pos = |i: usize| {
            coords[i]
                .as_f64()
                .map(|n| n as f32)
                .ok_or_else(|| Error::new(ErrorKind::Input, "invalid geometry"))
        };
        tab.tick().map_err(engine(ErrorKind::Input))?;
        tab.click(pos(0)?, pos(1)?);
        Ok(())
    };
    match cmd {
        Command::Initialize(_) | Command::Create(_) | Command::Count | Command::Close => {
            unreachable!()
        }
        Command::Navigate(_, snapshot) => {
            // Stay on the owner until classification is complete. A second queued
            // navigation cannot replace this response while its caller is suspended.
            if let Some(script) = snapshot {
                return classify(&script).await;
            }
        }
        Command::OpenDocument {
            snapshot, required, ..
        } => {
            let read = read_document(tab, host, end, &snapshot, &required).await;
            entry.interrupted_read = tab.pending_document();
            let read = read?;
            if read.document.is_some() {
                perf::navigation(tab, host, end).await;
            }
            return Ok(Output::Read(Box::new(read)));
        }
        Command::Capture(s) => {
            return tab
                .json_async::<Document>(host, end, &s)
                .await
                .map(Output::Document)
                .map_err(engine(ErrorKind::Eval));
        }
        Command::Evaluate(s) => return eval(&s).await.map(Output::Json),
        Command::ReadElement(s) => return wait(&s, false).await.map(Output::Json),
        Command::Wait(s) | Command::WaitDom(s) => {
            wait(&s, true).await?;
        }
        Command::Click(s) => click(&s).await?,
        Command::Press(key) => tab.press(&key).map_err(engine(ErrorKind::Input))?,
        Command::Fill(s, value) => {
            click(&s).await?;
            wait(
                &format!(
                    "(()=>{{const e=({s});return !!e && e.getRootNode().activeElement===e}})()"
                ),
                true,
            )
            .await?;
            if eval(&format!("typeof ({s}).select==='function'")).await? != true {
                return Err(Error::new(ErrorKind::Input, "not a text input"));
            }
            eval(&format!("({s}).select()")).await?;
            if value.is_empty() {
                eval(&format!(
                    "(()=>{{const e=({s});e.value='';e.dispatchEvent(new Event('input',{{bubbles:true}}))}})()"
                )).await?;
            }
            for c in value.chars() {
                tab.type_char(c);
            }
            wait(&format!("({s})?.value==={}", Value::from(value)), true).await?;
        }
        Command::PageResult(snapshot) => return classify(&snapshot).await,
        Command::Navigation => return Ok(Output::Navigation(tab.navigation())),
        Command::Events => return Ok(Output::Events(tab.drain_events())),
        Command::ClearHistory => tab
            .clear_history_async(host, end)
            .await
            .map_err(engine(ErrorKind::Navigate))?,
        Command::RequestCount => return Ok(Output::Json(tab.requests().into())),
    }
    Ok(Output::Json(Value::Null))
}

// Layout may wrap the command across several lines. Preserve the original
// text and Markdown; normalize only the strings used for readiness.
fn normalize(text: &str) -> String {
    text.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_ascii_lowercase()
}

#[derive(Debug, PartialEq)]
enum ReadStep {
    Sample,
    Pending,
    NewDocument,
    Stop(PageResult),
}

// NewWebView and a page-initiated replacement can each emit an early
// request event while the *previous* document still reports Complete.
// Never sample across that boundary or initiate a load from this code.
fn read_step(first: &Nav, current: &Nav, waiting: bool) -> ReadStep {
    let outcome = current.transport_result();
    if let Some(result) = outcome
        && !matches!(result, PageResult::Loading | PageResult::Unverified)
    {
        return ReadStep::Stop(result);
    }
    let requested = current.document_requests > first.document_requests;
    let completed = current.completed_loads > first.completed_loads;
    let same_url = first.url.is_some() && current.url == first.url;
    if waiting
        && same_url
        && matches!(first.status, Some(200..=299))
        && first.transport_result().is_none()
    {
        if !completed && (requested || outcome == Some(PageResult::Loading)) {
            return ReadStep::Pending;
        }
        if completed && requested && matches!(current.status, Some(200..=299)) && outcome.is_none()
        {
            return ReadStep::NewDocument;
        }
    }
    if let Some(result) = outcome {
        return ReadStep::Stop(result);
    }
    if current.completed_loads != first.completed_loads
        || current.document_requests != first.document_requests
        || current.url != first.url
        || current.status != first.status
    {
        return ReadStep::Stop(PageResult::Loading);
    }
    ReadStep::Sample
}

async fn read_document(
    tab: &Tab,
    host: &Host,
    end: Instant,
    snapshot: &str,
    required: &[String],
) -> Result<DocumentRead> {
    let mut first = tab.navigation();
    let without_body = |nav, outcome| {
        Ok(DocumentRead {
            nav,
            outcome,
            document: None,
        })
    };
    if let Some(outcome) = first.transport_result() {
        return without_body(first, outcome);
    }
    let mut delay = Duration::from_millis(16);
    let normalized: Vec<_> = required
        .iter()
        .map(|needle| normalize(needle))
        .filter(|s| !s.is_empty())
        .collect();
    let waiting = !normalized.is_empty();
    // A cheap hint may defer a scan, never accept a result. If the hint misses
    // visible text across hidden nodes, perform a bounded periodic full check.
    // textContent also contains scripts (including strings that future timers insert).
    // innerText is a hint, not the accepted document and not a cross-command cache.
    let hint = waiting.then(|| {
        format!(
            "(()=>{{const s=(document.body?.innerText??'').replace(/\\s+/g,' ').replace(/[A-Z]/g,c=>c.toLowerCase());return {}.every(t=>s.includes(t))}})()",
            serde_json::json!(normalized)
        )
    });
    let mut force = Instant::now() + Duration::from_millis(500);
    let mut sample_at = Instant::now();
    loop {
        if host.cancelled() {
            return Err(Error::new(ErrorKind::Cancelled, "cancelled"));
        }
        let nav = tab.navigation();
        let step = read_step(&first, &nav, waiting);
        if let ReadStep::Stop(result) = step {
            return without_body(nav, result);
        }
        let now = Instant::now();
        if now >= end {
            return Err(Error::new(
                ErrorKind::Timeout,
                "required document text did not appear",
            ));
        }
        if step == ReadStep::NewDocument {
            // Discard all previous evidence and sample the new successful
            // response. Keep the original deadline, across any number of loads.
            first = nav;
            delay = Duration::from_millis(16);
            sample_at = now;
        }
        if step == ReadStep::Pending || now < sample_at {
            let next = if step == ReadStep::Pending {
                now + Duration::from_millis(16)
            } else {
                sample_at
            };
            let revision = tab.revision();
            tab.changed_or_timer(host, revision, next.min(end))
                .await
                .map_err(engine(ErrorKind::Navigate))?;
            if tab.revision() != revision {
                sample_at = Instant::now();
            }

            continue;
        }
        if let Some(probe) = hint.as_ref()
            && now < force
            && end.saturating_duration_since(now) > Duration::from_millis(125)
        {
            perf::add("text_probes", 1);
            match tab.condition(host, end, probe, true).await {
                Ok(true) => {}
                Ok(false) => {
                    sample_at = Instant::now() + Duration::from_millis(4);
                    continue;
                }
                Err(e) if e == NAVIGATION_CHANGED => {
                    host.event(end.min(Instant::now() + Duration::from_millis(10)))
                        .await;
                    continue;
                }
                Err(e) => return Err(engine(ErrorKind::Eval)(e)),
            }
        }
        force = Instant::now() + Duration::from_millis(500);
        perf::add("full_scans", 1);
        let scan = perf::span("sample_elapsed_us");
        let evaluated = tab.json_async::<Document>(host, end, snapshot).await;
        drop(scan);
        let current = tab.navigation();
        match read_step(&first, &current, waiting) {
            ReadStep::Stop(result) => return without_body(current, result),
            ReadStep::Pending | ReadStep::NewDocument => continue,
            ReadStep::Sample => {}
        }
        let doc = evaluated.map_err(engine(ErrorKind::Eval))?;
        if doc.ready != "complete" || current.url.as_deref().is_some_and(|url| url != doc.url) {
            return without_body(current, PageResult::Loading);
        }
        // Match the exact same snapshot that is returned, not a previous innerText poll.
        let matched = normalized.is_empty() || {
            let text = normalize(&doc.text);
            normalized.iter().all(|needle| text.contains(needle))
        };
        if matched {
            if doc.text.is_empty() && !doc.nodes.iter().any(|n| n.actionable) {
                return without_body(current, PageResult::Empty);
            }
            return Ok(DocumentRead {
                nav: current,
                outcome: PageResult::Content,
                document: Some(doc),
            });
        }
        // Process wakeups without serializing the DOM on every frame.
        sample_at = Instant::now() + delay;
        delay = (delay * 2).min(Duration::from_millis(200));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use wisp_core::LoadPhase;

    #[test]
    fn replacement_needs_a_new_verified_completion_at_the_same_url() {
        let previous = Nav {
            url: Some("http://127.0.0.1/item".into()),
            phase: LoadPhase::Complete,
            completed_loads: 1,
            document_requests: 1,
            redirect_requests: 0,
            history_entries: 1,
            status: Some(200),
            network_error: false,
            challenge: false,
        };
        let mut next = previous.clone();
        assert_eq!(read_step(&previous, &next, true), ReadStep::Sample);
        next.document_requests += 1;
        next.status = None;
        assert_eq!(read_step(&previous, &next, true), ReadStep::Pending);
        assert_eq!(
            read_step(&previous, &next, false),
            ReadStep::Stop(PageResult::Unverified)
        );
        next.status = Some(403);
        assert_eq!(
            read_step(&previous, &next, true),
            ReadStep::Stop(PageResult::AccessDenied)
        );
        next.status = Some(200);
        next.challenge = true;
        assert_eq!(
            read_step(&previous, &next, true),
            ReadStep::Stop(PageResult::Challenge)
        );
        next.challenge = false;
        assert_eq!(read_step(&previous, &next, true), ReadStep::Pending);
        next.completed_loads += 1;
        assert_eq!(read_step(&previous, &next, true), ReadStep::NewDocument);
        assert_eq!(
            read_step(&previous, &next, false),
            ReadStep::Stop(PageResult::Loading)
        );
        next.status = None;
        assert_eq!(
            read_step(&previous, &next, true),
            ReadStep::Stop(PageResult::Unverified)
        );
        next.status = Some(200);
        next.url = Some("http://127.0.0.1/other".into());
        assert_eq!(
            read_step(&previous, &next, true),
            ReadStep::Stop(PageResult::Loading)
        );
    }
}
