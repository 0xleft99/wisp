//! One owner thread for Servo. Commands carry their own deadline and reply channel.
mod context;
pub use context::worker;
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
use wisp_servo::{Host, NAVIGATION_CHANGED, Tab};

/// The owner stores only weak leases. A cancelled Create cannot orphan a WebView.
pub struct Lease(mpsc::SyncSender<()>);
impl Drop for Lease {
    fn drop(&mut self) {
        let _ = self.0.try_send(());
    }
}
struct Entry {
    lease: std::sync::Weak<Lease>,
    tab: Option<Tab>,
    interrupted_read: bool,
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
    page: PageId,
    cmd: Command,
    deadline: Instant,
    cancel: Arc<AtomicBool>,
    reply: oneshot::Sender<Reply>,
}
pub struct Pending {
    rx: oneshot::Receiver<Reply>,
    cancel: Arc<AtomicBool>,
    wake: mpsc::SyncSender<()>,
}
impl Future for Pending {
    type Output = Reply;
    fn poll(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Reply> {
        Pin::new(&mut self.rx)
            .poll(cx)
            .map(|r| r.unwrap_or_else(|_| Err(closed())))
    }
}
impl Drop for Pending {
    fn drop(&mut self) {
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
                let mut pages = HashMap::<PageId, Entry>::new();
                let mut next = 0;
                let mut queued = std::collections::VecDeque::<(Instant, Job)>::new();
                if start.send(Ok(host.notifier())).is_err() {
                    return;
                }
                'owner: loop {
                    if host.spin().is_err() {
                        // Drop the receiver and all outstanding reply senders before engine teardown.
                        drop(rx);
                        break;
                    }
                    pages.retain(|_, entry| {
                        entry.lease.strong_count() > 0
                            && entry.tab.as_ref().is_none_or(|tab| tab.tick().is_ok())
                    });
                    // A false wait predicate gives the owner back to other pages.
                    // Never reorder operations on a single page, or replay an action.
                    let now = Instant::now();
                    while queued.len() < 256 {
                        match rx.try_recv() {
                            Ok(job) => queued.push_back((now, job)),
                            Err(mpsc::TryRecvError::Disconnected) => break 'owner,
                            Err(mpsc::TryRecvError::Empty) => break,
                        }
                    }
                    queued.retain(|(_, job)| !job.reply.is_closed());
                    let mut seen = std::collections::HashSet::new();
                    let mut delay = Duration::from_secs(60);
                    let ready = queued.iter().position(|(when, job)| {
                        if !seen.insert(job.page) {
                            return false;
                        }
                        delay = delay.min(when.saturating_duration_since(now));
                        *when <= now
                    });
                    let Some(index) = ready else {
                        host.park(delay);
                        continue;
                    };
                    let (_, mut job) = queued.remove(index).unwrap();
                    let retry = if let Command::Wait(s) = &job.cmd {
                        Some(s.clone())
                    } else {
                        None
                    };
                    host.cancellation(Some(job.cancel.clone()));
                    let result = dispatch(
                        &host,
                        &mut pages,
                        &mut next,
                        config,
                        job.page,
                        job.cmd,
                        job.deadline,
                    );
                    host.cancellation(None);
                    if let Some(expr) = retry
                        && matches!(result, Ok(Value::Bool(false)))
                    {
                        job.cmd = Command::Wait(expr);
                        let next_poll =
                            job.deadline.min(Instant::now() + Duration::from_millis(10));
                        queued.insert(index, (next_poll, job));
                    } else {
                        let _ = job.reply.send(result);
                    }
                }
                pages.clear();
                let _ = host.spin();
            })
            .map_err(|e| Error::new(ErrorKind::Internal, e.to_string()))?;
        let wake = ready
            .recv_timeout(config.timeout)
            .map_err(|e| Error::new(ErrorKind::Internal, format!("Servo initialization: {e}")))??;
        Ok(Self(Arc::new(Inner {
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
        let (reply, rx) = oneshot::channel();
        let cancel = Arc::new(AtomicBool::new(false));
        let deadline = Instant::now() + timeout.min(Duration::from_secs(3600));
        let job = Job {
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
        Pending {
            rx,
            cancel,
            wake: self.0.wake.clone(),
        }
    }
}

fn dispatch(
    host: &Host,
    pages: &mut HashMap<PageId, Entry>,
    next: &mut u64,
    config: Config,
    id: PageId,
    cmd: Command,
    end: Instant,
) -> Reply {
    if Instant::now() >= end {
        return Err(Error::new(ErrorKind::Timeout, "expired in queue"));
    }
    if matches!(cmd, Command::Initialize(_)) {
        return Err(Error::new(ErrorKind::Invalid, "already initialized"));
    }
    if matches!(cmd, Command::Count) {
        return Ok(pages.len().into());
    }
    if let Command::Create(lease) = cmd {
        *next += 1;
        pages.insert(
            PageId(*next),
            Entry {
                lease,
                tab: None,
                interrupted_read: false,
            },
        );
        return Ok(Value::from(*next));
    }
    // A handle is not a navigation. As in Servo's shell, give a new
    // WebView its first URL directly. Materialize a blank document only
    // for callers that actually operate on one before their first open.
    let entry = pages.get_mut(&id).ok_or_else(closed)?;
    if matches!(cmd, Command::Close) {
        pages.remove(&id);
        return Ok(Value::Null);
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
    let previous = if let Some(tab) = entry.tab.as_ref() {
        target.map(|url| {
            let prev = tab.completed();
            tab.load(url);
            prev
        })
    } else {
        let initial = target.unwrap_or_else(|| Url::parse("about:blank").unwrap());
        entry.tab = Some(
            host.create(initial, config.width, config.height)
                .map_err(engine(ErrorKind::Internal))?,
        );
        Some(0)
    };
    let tab = entry.tab.as_ref().ok_or_else(closed)?;
    if let Some(previous) = previous
        && let Err(e) = tab.until(host, end, "navigate", || {
            (tab.completed() > previous).then_some(())
        })
    {
        // A cancelled first read invalidates only its provisional blank view.
        // A real navigation still invalidates the handle on failure: never
        // let a late completion satisfy a later request.
        if implicit_blank {
            entry.tab = None;
        } else {
            pages.remove(&id);
        }
        return Err(engine(ErrorKind::Navigate)(e));
    }
    let eval = |s: &str| tab.json(host, end, s).map_err(engine(ErrorKind::Eval));
    let follow_navigation = matches!(cmd, Command::Wait(_));
    let wait = |s: &str, predicate: bool| loop {
        if host.cancelled() {
            break Err(Error::new(ErrorKind::Cancelled, "cancelled"));
        }
        if Instant::now() >= end {
            break Err(Error::new(ErrorKind::Timeout, "condition unmet"));
        }
        let v = if predicate {
            match tab.predicate(host, end, s) {
                Ok(value) => Value::Bool(value),
                // Only explicit polling conditions may follow a replacement.
                // Never replay an evaluation, click or fill in a new document.
                Err(e) if follow_navigation && e == NAVIGATION_CHANGED => {
                    tab.wait_for_document(host, end)
                        .map_err(engine(ErrorKind::Navigate))?;
                    continue;
                }
                Err(e) => return Err(engine(ErrorKind::Eval)(e)),
            }
        } else {
            eval(s)?
        };
        if follow_navigation || (!v.is_null() && v != false) {
            break Ok(v);
        }
        host.park(Duration::from_millis(10).min(end.saturating_duration_since(Instant::now())));
    };
    let classify = |snapshot: &str| -> Reply {
        let read = read_document(tab, host, end, snapshot, &[])?;
        serde_json::to_value(read.outcome)
            .map_err(|e| Error::new(ErrorKind::Internal, e.to_string()))
    };
    let click = |target: &str| -> Result<()> {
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
        let coords = wait(&script, false)?;
        let pos = |i: usize| {
            coords[i]
                .as_f64()
                .map(|n| n as f32)
                .ok_or_else(|| Error::new(ErrorKind::Input, "invalid geometry"))
        };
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
                return classify(&script);
            }
        }
        Command::OpenDocument {
            snapshot, required, ..
        } => {
            let read = read_document(tab, host, end, &snapshot, &required);
            entry.interrupted_read = tab.pending_document();
            return serde_json::to_value(read?)
                .map_err(|e| Error::new(ErrorKind::Internal, e.to_string()));
        }
        Command::Evaluate(s) => return eval(&s),
        Command::ReadElement(s) => return wait(&s, false),
        Command::Wait(s) => {
            if wait(&s, true)? == false {
                return Ok(Value::Bool(false));
            }
        }
        Command::Click(s) => click(&s)?,
        Command::Press(key) => tab.press(&key).map_err(engine(ErrorKind::Input))?,
        Command::Fill(s, value) => {
            click(&s)?;
            wait(
                &format!(
                    "(()=>{{const e=({s});return !!e && e.getRootNode().activeElement===e}})()"
                ),
                true,
            )?;
            if eval(&format!("typeof ({s}).select==='function'"))? != true {
                return Err(Error::new(ErrorKind::Input, "not a text input"));
            }
            eval(&format!("({s}).select()"))?;
            if value.is_empty() {
                eval(&format!(
                    "(()=>{{const e=({s});e.value='';e.dispatchEvent(new Event('input',{{bubbles:true}}))}})()"
                ))?;
            }
            for c in value.chars() {
                tab.type_char(c);
            }
            wait(&format!("({s})?.value==={}", Value::from(value)), true)?;
        }
        Command::PageResult(snapshot) => return classify(&snapshot),
        Command::Navigation => {
            return serde_json::to_value(tab.navigation())
                .map_err(|e| Error::new(ErrorKind::Internal, e.to_string()));
        }
        Command::Events => {
            return serde_json::to_value(tab.drain_events())
                .map_err(|e| Error::new(ErrorKind::Internal, e.to_string()));
        }
        Command::ClearHistory => tab
            .clear_history(host, end)
            .map_err(engine(ErrorKind::Navigate))?,
        Command::RequestCount => return Ok(tab.requests().into()),
    }
    Ok(Value::Null)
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

fn read_document(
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
            host.park(next.min(end).saturating_duration_since(now));
            host.spin().map_err(engine(ErrorKind::Internal))?;
            tab.tick().map_err(engine(ErrorKind::Navigate))?;
            continue;
        }
        let evaluated = tab.json(host, end, snapshot);
        let current = tab.navigation();
        match read_step(&first, &current, waiting) {
            ReadStep::Stop(result) => return without_body(current, result),
            ReadStep::Pending | ReadStep::NewDocument => continue,
            ReadStep::Sample => {}
        }
        let doc: Document = serde_json::from_value(evaluated.map_err(engine(ErrorKind::Eval))?)
            .map_err(|e| Error::new(ErrorKind::Eval, e.to_string()))?;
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
