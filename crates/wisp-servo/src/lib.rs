//! Thread-affine Servo host. Frames are presented to an offscreen surface only.
pub mod perf;
mod profile;
pub use profile::validate_profile;
use serde::de::DeserializeOwned;
use servo::{
    DevicePoint, EventLoopWaker, InputEvent, Key, KeyState, KeyboardEvent, LoadStatus, MouseButton,
    MouseButtonAction, MouseButtonEvent, MouseMoveEvent, RenderingContext, Servo, ServoBuilder,
    SoftwareRenderingContext, WebResourceLoad, WebView, WebViewBuilder, WebViewDelegate,
};
use servo::{NamedKey, ServoDelegate, ServoError};
use std::collections::VecDeque;
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    sync::mpsc::{self, Receiver, SyncSender},
    time::{Duration, Instant},
};
use url::Url;
use wisp_core::{EventBatch, LoadPhase, Nav, PageEvent};

fn phase(status: LoadStatus) -> LoadPhase {
    match status {
        LoadStatus::Started => LoadPhase::Started,
        LoadStatus::HeadParsed => LoadPhase::HeadParsed,
        LoadStatus::Complete => LoadPhase::Complete,
        LoadStatus::Stopped => LoadPhase::Stopped,
    }
}

pub type Result<T> = std::result::Result<T, String>;
pub const NAVIGATION_CHANGED: &str = "navigation replaced evaluation";
#[derive(Clone)]
struct Wake(SyncSender<()>);
impl EventLoopWaker for Wake {
    fn clone_box(&self) -> Box<dyn EventLoopWaker> {
        Box::new(self.clone())
    }
    fn wake(&self) {
        let _ = self.0.try_send(());
    }
}

/// Owner-local notification. Servo callbacks are dispatched by Host::spin.
#[derive(Clone, Default)]
pub struct Activity(Rc<Cell<bool>>);
impl Activity {
    fn notify(&self) {
        self.0.set(true);
    }
    pub fn take(&self) -> bool {
        self.0.replace(false)
    }
}

#[derive(Default)]
struct State {
    activity: Activity,
    history_epoch: Cell<u64>,
    fixture_screen: Option<servo::ScreenGeometry>,
    frames: Cell<u64>,
    changes: Cell<u64>,
    last_paint: Cell<Option<Instant>>,
    complete: Cell<u64>,
    dirty: Cell<bool>,
    requests: Cell<u64>,
    documents: Cell<u64>,
    pending_document: Cell<bool>,
    redirects: Cell<u64>,
    history: Cell<usize>,
    events: RefCell<VecDeque<PageEvent>>,
    dropped: Cell<u64>,
    failure: RefCell<Option<String>>,
}
impl State {
    fn state_changed(&self) {
        self.activity.notify();
        self.changes.set(self.changes.get().wrapping_add(1));
    }
    fn record(&self, event: PageEvent) {
        let mut queue = self.events.borrow_mut();
        if queue.len() == 128 {
            queue.pop_front();
            self.dropped.set(self.dropped.get().saturating_add(1));
        }
        queue.push_back(event);
    }
}
impl WebViewDelegate for State {
    fn screen_geometry(&self, _: WebView) -> Option<servo::ScreenGeometry> {
        self.fixture_screen
    }
    fn request_navigation(&self, _: WebView, request: servo::NavigationRequest) {
        if self.fixture_screen.is_some() && !wisp_navigation::loopback(&request.url) {
            request.deny();
        }
    }
    fn notify_history_changed(&self, _: WebView, entries: Vec<Url>, current: usize) {
        self.history_epoch
            .set(self.history_epoch.get().wrapping_add(1));
        self.state_changed();
        self.history.set(entries.len());
        self.record(PageEvent::History {
            entries: entries.len(),
            current,
        });
    }
    fn notify_url_changed(&self, _: WebView, _: Url) {
        self.state_changed();
        self.record(PageEvent::UrlChanged);
    }
    fn notify_new_frame_ready(&self, _: WebView) {
        self.state_changed();
        perf::add("frame_notifications", 1);
        if self.dirty.replace(true) {
            perf::add("merged_frames", 1);
        }
    }
    fn notify_page_title_changed(&self, _: WebView, _: Option<String>) {
        self.state_changed();
    }
    fn notify_load_status_changed(&self, _: WebView, status: LoadStatus) {
        self.state_changed();
        self.record(PageEvent::Load {
            phase: phase(status),
        });
        if matches!(status, LoadStatus::Complete | LoadStatus::Stopped) {
            self.pending_document.set(false);
        }
        if status == LoadStatus::Complete {
            self.complete.set(self.complete.get() + 1);
        }
    }
    fn notify_crashed(&self, _: WebView, reason: String, _: Option<String>) {
        self.activity.notify();
        *self.failure.borrow_mut() = Some(reason);
    }
    fn notify_closed(&self, _: WebView) {
        self.activity.notify();
        *self.failure.borrow_mut() = Some("closed".into());
    }
    fn load_web_resource(&self, _: WebView, load: WebResourceLoad) {
        let request = load.request();
        if self.fixture_screen.is_some() && !wisp_navigation::loopback(request.url.as_url()) {
            let response = servo::WebResourceResponse::new(request.url.as_url().clone());
            load.intercept(response).cancel();
            return;
        }
        if request.is_for_main_frame {
            self.state_changed();
            self.pending_document.set(true);
            self.documents.set(self.documents.get() + 1);
            if request.is_redirect {
                self.redirects.set(self.redirects.get() + 1);
            }
            self.record(PageEvent::DocumentRequest {
                redirect: request.is_redirect,
            });
        }
        perf::add("requests", 1);
        self.requests.set(self.requests.get() + 1);
    }
}

/// Connection loss is terminal for the owner, not a timeout in each tab.
#[derive(Default)]
struct BackendHealth {
    disconnected: Cell<bool>,
}
impl ServoDelegate for BackendHealth {
    fn notify_error(&self, error: ServoError) {
        if matches!(error, ServoError::LostConnectionWithBackend) {
            self.disconnected.set(true);
        }
    }
}
impl BackendHealth {
    fn check(&self) -> Result<()> {
        if self.disconnected.get() {
            Err("Servo backend disconnected".into())
        } else {
            Ok(())
        }
    }
}
pub struct Host {
    surfaces: Rc<SurfaceCache>,
    alarm: Cell<Option<Instant>>,
    _trace: perf::Trace,
    fixture: Option<profile::Fixture>,
    health: Rc<BackendHealth>,
    servo: Servo,
    wakes: Receiver<()>,
    tx: SyncSender<()>,
    cancel: RefCell<Option<std::sync::Arc<std::sync::atomic::AtomicBool>>>,
}
pub struct Tab {
    navigation: wisp_navigation::Registration,
    view: WebView,
    state: Rc<State>,
    // Drop after the view. Never retain the view, its delegate or its store.
    _surface: SurfaceLease,
}

#[derive(Default)]
struct SurfaceCache(RefCell<Vec<Rc<SoftwareRenderingContext>>>);

struct SurfaceLease {
    context: Rc<SoftwareRenderingContext>,
    cache: std::rc::Weak<SurfaceCache>,
}
impl Drop for SurfaceLease {
    fn drop(&mut self) {
        let Some(cache) = self.cache.upgrade() else {
            return;
        };
        let size = self.context.size();
        // Retain at most two small surfaces, never oversized framebuffers.
        if u64::from(size.width) * u64::from(size.height) > 2_097_152 {
            return;
        }
        let mut pool = cache.0.borrow_mut();
        if pool.len() == 2 {
            pool.remove(0);
        }
        pool.push(self.context.clone());
        perf::peak("cached_surfaces", pool.len() as u64);
    }
}
impl Host {
    pub fn start() -> Result<Self> {
        Self::start_with_profile(None)
    }
    pub fn permits(&self, url: &Url) -> bool {
        self.fixture.is_none() || wisp_navigation::loopback(url)
    }
    pub fn start_with_profile(profile: Option<&wisp_core::Fingerprint>) -> Result<Self> {
        // Both Servo options and SpiderMonkey initialization are process-wide.
        // JS_ShutDown is terminal; never re-enter ServoBuilder after final drop.
        static INITIALIZED: std::sync::OnceLock<()> = std::sync::OnceLock::new();
        INITIALIZED.set(()).map_err(|_|"Servo cannot be reinitialized in this process; reuse one Browser and open new pages".to_string())?;
        if rustls::crypto::CryptoProvider::get_default().is_none() {
            let _ = rustls::crypto::aws_lc_rs::default_provider().install_default();
        }
        let trace = perf::Trace::start();
        let _startup = perf::span("engine_init_us");
        let (tx, wakes) = mpsc::sync_channel(1);
        let mut builder = ServoBuilder::default();
        if let Some(p) = profile {
            builder = builder.preferences(profile::preferences(p));
        }
        let servo = builder.event_loop_waker(Box::new(Wake(tx.clone()))).build();
        let health = Rc::new(BackendHealth::default());
        servo.set_delegate(health.clone());
        Ok(Self {
            surfaces: Rc::default(),
            _trace: trace,
            alarm: Cell::new(None),
            fixture: profile
                .map(|p| profile::Fixture::new(&servo, p))
                .transpose()?,
            health,
            servo,
            wakes,
            tx,
            cancel: Default::default(),
        })
    }
    pub fn tab(&self, url: Url) -> Result<Tab> {
        self.create(url, 800, 600)
    }
    pub fn notifier(&self) -> SyncSender<()> {
        self.tx.clone()
    }
    pub fn cancellation(&self, flag: Option<std::sync::Arc<std::sync::atomic::AtomicBool>>) {
        *self.cancel.borrow_mut() = flag;
    }
    pub fn cancelled(&self) -> bool {
        self.cancel
            .borrow()
            .as_ref()
            .is_some_and(|v| v.load(std::sync::atomic::Ordering::Acquire))
    }
    pub fn create(&self, url: Url, width: u32, height: u32) -> Result<Tab> {
        self.create_scheduled(url, width, height, Activity::default())
    }
    pub fn create_scheduled(
        &self,
        url: Url,
        width: u32,
        height: u32,
        activity: Activity,
    ) -> Result<Tab> {
        let _measure = perf::span("webview_create_us");
        perf::add("webviews", 1);
        let fixture = self.fixture.as_ref();
        if !self.permits(&url) && url.as_str() != "about:blank" {
            return Err("loopback fixture only".into());
        }
        let v = fixture.map(|f| &f.viewport);
        let d = v.and_then(|v| v.device_scale_factor).unwrap_or(1.0);
        let width = (v.and_then(|v| v.width).unwrap_or(width) as f32 * d).round() as u32;
        let height = (v.and_then(|v| v.height).unwrap_or(height) as f32 * d).round() as u32;
        let size = (width, height).into();
        let cached = {
            let mut pool = self.surfaces.0.borrow_mut();
            // A retired renderer can still hold a strong or weak reference.
            let index = pool
                .iter_mut()
                .rposition(|item| Rc::get_mut(item).is_some_and(|ctx| ctx.size() == size));
            index.map(|i| pool.swap_remove(i))
        };
        let ctx = if let Some(context) = cached {
            perf::add("surface_reuses", 1);
            context
        } else {
            perf::add("surface_allocations", 1);
            Rc::new(
                SoftwareRenderingContext::new(size)
                    .map_err(|e| format!("software context: {e:?}"))?,
            )
        };
        let surface = SurfaceLease {
            context: ctx.clone(),
            cache: Rc::downgrade(&self.surfaces),
        };
        ctx.make_current().map_err(|e| format!("activate: {e:?}"))?;
        let state = Rc::new(State {
            activity,
            fixture_screen: fixture.map(|f| f.geometry),
            ..State::default()
        });
        let mut builder = WebViewBuilder::new(&self.servo, ctx)
            .delegate(state.clone())
            .url(url);
        if let Some(f) = fixture {
            builder = builder
                .hidpi_scale_factor(euclid::Scale::new(d))
                .user_content_manager(f.manager.clone());
        }
        let (navigation, view) = wisp_navigation::Registration::with_fixture(
            || {
                let view = builder.build();
                (view.id(), view)
            },
            fixture.map(|f| f.headers.clone()),
        );
        view.show();
        Ok(Tab {
            view,
            state,
            navigation,
            _surface: surface,
        })
    }
    pub fn spin(&self) -> Result<()> {
        self.health.check()?;
        perf::add("event_loop_turns", 1);
        let _measure = perf::span("spin_us");
        self.servo.spin_event_loop();
        self.health.check()
    }
    pub fn park(&self, limit: Duration) {
        let _measure = perf::span("park_us");
        if self.wakes.recv_timeout(limit).is_ok() {
            perf::add("wakeups", 1);
        }
    }

    /// Isolate this poll's timer (including any deferred paint) from other pages.
    pub fn scoped_alarm<T>(&self, poll: impl FnOnce() -> T) -> (T, Option<Instant>) {
        let outer = self.alarm.take();
        let value = poll();
        let own = self.alarm.replace(outer);
        (value, own)
    }
    /// Register the earliest fallback, not one OS timer per page.
    pub fn arm(&self, at: Instant) {
        self.alarm
            .set(Some(self.alarm.get().map_or(at, |old| old.min(at))));
    }
    pub fn next_delay(&self) -> Duration {
        self.alarm.take().map_or(Duration::from_secs(60), |t| {
            t.saturating_duration_since(Instant::now())
        })
    }
    pub async fn event(&self, until: Instant) {
        let mut yielded = false;
        std::future::poll_fn(|_| {
            if yielded {
                return std::task::Poll::Ready(());
            }
            self.arm(until);
            yielded = true;
            std::task::Poll::Pending
        })
        .await
    }

    fn drive<T>(&self, future: impl Future<Output = Result<T>>) -> Result<T> {
        let mut f = std::pin::pin!(future);
        let mut cx = std::task::Context::from_waker(std::task::Waker::noop());
        loop {
            self.spin()?;
            if let std::task::Poll::Ready(value) = f.as_mut().poll(&mut cx) {
                return value;
            }
            self.park(self.next_delay());
        }
    }
}
impl Tab {
    pub fn tick(&self) -> Result<()> {
        self.paint(None)
    }
    /// Merge notifications within a refresh interval. Input still forces a flush.
    pub fn refresh(&self, host: &Host) -> Result<()> {
        self.paint(Some(host))
    }
    fn paint(&self, host: Option<&Host>) -> Result<()> {
        if let Some(e) = self.state.failure.borrow().as_ref() {
            return Err(e.clone());
        }
        if !self.state.dirty.get() {
            return Ok(());
        }
        if let (Some(host), Some(last)) = (host, self.state.last_paint.get()) {
            let next = last + Duration::from_millis(16);
            if Instant::now() < next {
                host.arm(next);
                return Ok(());
            }
        }
        if self.state.dirty.replace(false) {
            self.state.last_paint.set(Some(Instant::now()));
            perf::add("paints", 1);
            let paint = perf::span("paint_us");
            let ctx = self.view.rendering_context();
            ctx.make_current().map_err(|e| format!("current: {e:?}"))?;
            self.view.paint();
            drop(paint);
            let _present = perf::span("present_us");
            ctx.present();
            self.state.frames.set(self.state.frames.get() + 1);
        }
        Ok(())
    }
    pub fn drain_events(&self) -> EventBatch {
        EventBatch {
            dropped: self.state.dropped.replace(0),
            events: self.state.events.borrow_mut().drain(..).collect(),
        }
    }
    pub fn history_epoch(&self) -> u64 {
        self.state.history_epoch.get()
    }

    /// Load and history are delivered over different Servo channels. A Complete
    /// can still expose the previous URL. Wait only for the current commit;
    /// never grant status from a different URL or start another request.
    pub async fn await_commit(&self, host: &Host, previous: u64, end: Instant) -> Result<()> {
        if self.history_epoch() != previous {
            return Ok(());
        }
        let limit = end.min(Instant::now() + Duration::from_millis(150));
        let mut waited = false;
        while self.history_epoch() == previous && self.view.load_status() == LoadStatus::Complete {
            if self
                .view
                .url()
                .is_some_and(|url| self.navigation.read(&url).is_some())
            {
                break;
            }
            if Instant::now() >= limit {
                perf::add("commit_unmatched", 1);
                break;
            }
            if !waited {
                perf::add("commit_waits", 1);
                waited = true;
            }
            self.changed_or_timer(host, self.revision(), limit).await?;
        }
        if waited && self.history_epoch() != previous {
            perf::add("late_history", 1);
        }
        Ok(())
    }
    pub fn navigation(&self) -> Nav {
        use wisp_navigation::Outcome;
        let url = self.view.url();
        let outcome = url.as_ref().and_then(|u| self.navigation.read(u));
        let (status, challenge, network_error) = match outcome {
            Some(Outcome::Http { status, challenge }) if (100..600).contains(&status) => {
                (Some(status), challenge, false)
            }
            Some(Outcome::NetworkError) => (None, false, true),
            _ => (None, false, false),
        };
        Nav {
            url: url.map(String::from),
            phase: phase(self.view.load_status()),
            completed_loads: self.completed(),
            document_requests: self.state.documents.get(),
            redirect_requests: self.state.redirects.get(),
            history_entries: self.state.history.get(),
            status,
            challenge,
            network_error,
        }
    }
    pub fn clear_history(&self, host: &Host, end: Instant) -> Result<()> {
        host.drive(self.clear_history_async(host, end))
    }
    pub async fn clear_history_async(&self, host: &Host, end: Instant) -> Result<()> {
        if self.state.history.get() <= 1 {
            return Ok(());
        }
        self.view.clear_session_history();
        self.until_async(host, end, "clear history", || {
            (self.state.history.get() == 1).then_some(())
        })
        .await
    }
    /// The network delegate can observe the replacement before Servo posts Started.
    pub fn pending_document(&self) -> bool {
        self.state.pending_document.get()
    }
    // A replacement may start before Started and the old document can still
    // answer JS calls. Check both request and load counts, even at the same URL.
    fn evaluation_epoch(&self) -> Option<(u64, u64)> {
        if self.pending_document()
            || matches!(
                self.view.load_status(),
                LoadStatus::Started | LoadStatus::HeadParsed
            )
        {
            return None;
        }
        Some((self.state.documents.get(), self.completed()))
    }
    pub fn completed(&self) -> u64 {
        self.state.complete.get()
    }
    pub fn frames(&self) -> u64 {
        self.state.frames.get()
    }
    pub fn requests(&self) -> u64 {
        self.state.requests.get()
    }
    pub fn load(&self, url: Url) {
        self.navigation.reset();
        self.view.load(url);
    }
    pub fn evaluate(&self, script: &str, done: impl FnOnce(Result<JSValue>) + 'static) {
        perf::add("js_submissions", 1);
        self.view
            .evaluate_javascript(script, move |r| done(r.map_err(|e| format!("JS: {e:?}"))));
    }
    pub fn click(&self, x: f32, y: f32) {
        let d = self.view.hidpi_scale_factor().get();
        let point = DevicePoint::new(x * d, y * d).into();
        self.view
            .notify_input_event(InputEvent::MouseMove(MouseMoveEvent::new(point)));
        for action in [MouseButtonAction::Down, MouseButtonAction::Up] {
            self.view
                .notify_input_event(InputEvent::MouseButton(MouseButtonEvent::new(
                    action,
                    MouseButton::Primary,
                    point,
                )));
        }
    }
    pub fn type_char(&self, c: char) {
        self.dispatch_key(Key::Character(c.to_string()));
    }
    pub fn press(&self, name: &str) -> Result<()> {
        let named = match name {
            "Enter" => NamedKey::Enter,
            "Tab" => NamedKey::Tab,
            "Escape" => NamedKey::Escape,
            "Backspace" => NamedKey::Backspace,
            "Delete" => NamedKey::Delete,
            "ArrowUp" => NamedKey::ArrowUp,
            "ArrowDown" => NamedKey::ArrowDown,
            "ArrowLeft" => NamedKey::ArrowLeft,
            "ArrowRight" => NamedKey::ArrowRight,
            "Home" => NamedKey::Home,
            "End" => NamedKey::End,
            "Space" => {
                self.type_char(' ');
                return Ok(());
            }
            _ => {
                let mut chars = name.chars();
                if let (Some(c), None) = (chars.next(), chars.next()) {
                    self.type_char(c);
                    return Ok(());
                }
                return Err("expected a single character or a supported key name".into());
            }
        };
        self.dispatch_key(Key::Named(named));
        Ok(())
    }
    fn dispatch_key(&self, key: Key) {
        for state in [KeyState::Down, KeyState::Up] {
            self.view
                .notify_input_event(InputEvent::Keyboard(KeyboardEvent::from_state_and_key(
                    state,
                    key.clone(),
                )));
        }
    }
    pub fn until<T>(
        &self,
        host: &Host,
        deadline: Instant,
        what: &str,
        mut check: impl FnMut() -> Option<T>,
    ) -> Result<T> {
        loop {
            if host.cancelled() {
                return Err("cancelled".into());
            }
            host.spin()?;
            self.tick()?;
            if let Some(out) = check() {
                return Ok(out);
            }
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return Err(format!(
                    "timeout: {what}, loads={}, frames={}",
                    self.completed(),
                    self.frames()
                ));
            }
            host.park(left);
        }
    }
    /// Suspend without blocking other WebViews. Only the owner may poll this future.
    pub async fn until_async<T>(
        &self,
        host: &Host,
        end: Instant,
        what: &str,
        mut check: impl FnMut() -> Option<T>,
    ) -> Result<T> {
        loop {
            if host.cancelled() {
                return Err("cancelled".into());
            }
            self.refresh(host)?;
            if let Some(value) = check() {
                return Ok(value);
            }
            if Instant::now() >= end {
                return Err(format!("timeout: {what}"));
            }
            host.event(end).await;
        }
    }
    pub fn revision(&self) -> u64 {
        self.state.changes.get()
    }
    pub async fn changed_or_timer(&self, host: &Host, revision: u64, end: Instant) -> Result<()> {
        loop {
            if host.cancelled() {
                return Err("cancelled".into());
            }
            self.refresh(host)?;
            if self.revision() != revision || Instant::now() >= end {
                return Ok(());
            }
            host.event(end).await;
        }
    }
    pub fn eval(&self, host: &Host, deadline: Instant, script: &str) -> Result<JSValue> {
        host.drive(self.eval_async(host, deadline, script))
    }
    async fn eval_async(&self, host: &Host, deadline: Instant, script: &str) -> Result<JSValue> {
        let epoch = self.evaluation_epoch().ok_or(NAVIGATION_CHANGED)?;
        let answer = Rc::new(RefCell::new(None));
        let slot = answer.clone();
        let activity = self.state.activity.clone();
        self.evaluate(script, move |value| {
            *slot.borrow_mut() = Some(value);
            activity.notify();
        });
        self.until_async(host, deadline, "evaluate", || {
            if self.evaluation_epoch() != Some(epoch) {
                return Some(Err(NAVIGATION_CHANGED.into()));
            }
            answer.borrow_mut().take()
        })
        .await?
    }
    pub fn json(
        &self,
        host: &Host,
        deadline: Instant,
        expression: &str,
    ) -> Result<serde_json::Value> {
        host.drive(self.json_async(host, deadline, expression))
    }
    pub async fn json_async<T: DeserializeOwned>(
        &self,
        host: &Host,
        deadline: Instant,
        expression: &str,
    ) -> Result<T> {
        self.evaluate_json(host, deadline, expression, false, false)
            .await
    }
    pub fn wait_for_document(&self, host: &Host, deadline: Instant) -> Result<()> {
        self.until(host, deadline, "document replacement", || {
            self.evaluation_epoch().map(|_| ())
        })
    }
    pub async fn document_settled(&self, host: &Host, deadline: Instant) -> Result<()> {
        self.until_async(host, deadline, "document replacement", || {
            self.evaluation_epoch().map(|_| ())
        })
        .await
    }
    pub fn predicate(&self, host: &Host, deadline: Instant, expr: &str) -> Result<bool> {
        host.drive(self.condition(host, deadline, expr, false))
    }
    pub async fn condition(
        &self,
        host: &Host,
        end: Instant,
        expr: &str,
        observe: bool,
    ) -> Result<bool> {
        self.evaluate_json(host, end, expr, true, observe).await
    }
    async fn evaluate_json<T: DeserializeOwned>(
        &self,
        host: &Host,
        deadline: Instant,
        expression: &str,
        predicate: bool,
        observe: bool,
    ) -> Result<T> {
        let _span = perf::span("evaluation_elapsed_us");
        // MutationObserver is scoped to SDK-built synchronous DOM predicates.
        // Arbitrary user expressions are never replayed by this adapter.
        let guarded;
        let expression = if observe {
            guarded = format!("({})(()=>({expression}),box)", include_str!("observe.js"));
            &guarded
        } else {
            expression
        };
        use std::sync::atomic::{AtomicU64, Ordering};
        static SEQ: AtomicU64 = AtomicU64::new(1);
        let key = format!("__wisp_result_{}", SEQ.fetch_add(1, Ordering::Relaxed));
        let script = format!(
            r#"(() => {{
                const box={{result:null}};
                (async()=>{{
                    try {{
                        let v=({expression}
                        );
                        if (typeof v?.then==="function") v=await v;
                        box.result=JSON.stringify({{value:{predicate}?!!v:(v===undefined?null:v)}});
                    }} catch(e) {{
                        box.result=JSON.stringify({{error:String(e)}});
                    }}
                }})();
                if (box.result!==null) return box.result;
                const k='{key}';
                if (k in globalThis) throw Error("result slot in use");
                box.owner=k;
                Object.defineProperty(globalThis,k,{{value:box,configurable:true}});
                return null;
            }})()"#
        );
        let epoch = self.evaluation_epoch().ok_or(NAVIGATION_CHANGED)?;
        // Waits may expire after the script was submitted but before its
        // first callback. Release only our pending result in that document.
        let discard = || {
            if self.evaluation_epoch() == Some(epoch) {
                let cleanup = format!(
                    "if (Object.getOwnPropertyDescriptor(globalThis,'{key}')?.value?.owner==='{key}') {{globalThis.{key}.dispose?.();delete globalThis.{key}}}"
                );
                self.evaluate(&cleanup, |_| {});
            }
        };
        let first = match self.eval_async(host, deadline, &script).await {
            Ok(value) => value,
            Err(error) => {
                if error == "cancelled" || error.starts_with("timeout:") {
                    discard();
                }
                return Err(error);
            }
        };
        match first {
            JSValue::String(s) => return decode_envelope(&s),
            JSValue::Null => {}
            _ => return Err("invalid evaluation result".into()),
        }
        // Consume and release in the same JS evaluation, before the next
        // queued SDK call or page task can observe an already read result.
        let read = format!(
            r#"(()=>{{
            const slot = globalThis.{key};
            if(slot?.owner!=='{key}') return undefined;
            const result=slot.result;
            if(result!==null) delete globalThis.{key};
            return result;
        }})()"#
        );
        // Observed predicates already have a mutation subscription in the
        // document. Don't repeatedly read its result slot during the same frame.
        let pending_since = Instant::now();
        let mut delay = Duration::from_millis(if observe { 8 } else { 1 });
        let result = async {
            loop {
                if Instant::now() >= deadline {
                    return Err("timeout: promise".into());
                }
                // Never read a suspended expression's slot in another realm.
                if self.evaluation_epoch() != Some(epoch) {
                    return Err(NAVIGATION_CHANGED.into());
                }
                let revision = self.revision();
                let now = Instant::now();
                let remaining = deadline.saturating_duration_since(now);
                let interval = if remaining > Duration::from_millis(4) {
                    delay.min(remaining / 2)
                } else {
                    delay
                };
                let until = deadline.min(now + interval);
                self.changed_or_timer(host, revision, until).await?;
                if self.evaluation_epoch() != Some(epoch) {
                    return Err(NAVIGATION_CHANGED.into());
                }
                if Instant::now() >= deadline {
                    return Err("timeout: promise".into());
                }
                // Keep short promises responsive; ease off only for long
                // outstanding operations without an observable DOM change.
                let long_wait = !observe && pending_since.elapsed() >= Duration::from_millis(250);
                delay = (delay * 2).min(Duration::from_millis(if long_wait { 48 } else { 32 }));
                perf::add("promise_checks", 1);
                let value = self.eval_async(host, deadline, &read).await?;
                match value {
                    JSValue::String(s) => return decode_envelope(&s),
                    JSValue::Null => continue,
                    _ => return Err("missing result slot".into()),
                }
            }
        }
        .await;
        if result.is_err() {
            discard();
        }
        result
    }
}

fn decode_envelope<T: DeserializeOwned>(s: &str) -> Result<T> {
    #[derive(serde::Deserialize)]
    struct Envelope<T> {
        value: T,
    }
    #[derive(serde::Deserialize)]
    struct Failure {
        error: String,
    }
    let _span = perf::span("decode_us");
    perf::add("json_bytes", s.len() as u64);
    serde_json::from_str::<Envelope<T>>(s)
        .map(|r| r.value)
        .map_err(|e| {
            serde_json::from_str::<Failure>(s)
                .map(|r| format!("JS: {}", r.error))
                .unwrap_or_else(|_| e.to_string())
        })
}
pub use servo::JSValue;

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn backend_disconnect_is_terminal() {
        let health = BackendHealth::default();
        health.check().unwrap();
        health.notify_error(ServoError::LostConnectionWithBackend);
        assert!(health.check().is_err());
        assert!(health.check().is_err());
    }
    #[test]
    fn event_queue_drops_oldest_without_storing_document_data() {
        let state = State::default();
        for i in 0..135 {
            state.record(PageEvent::History {
                entries: i + 1,
                current: i,
            });
        }
        assert_eq!(state.dropped.get(), 7);
        let q = state.events.borrow();
        assert_eq!(q.len(), 128);
        assert_eq!(
            q.front(),
            Some(&PageEvent::History {
                entries: 8,
                current: 7
            })
        );
    }
}
