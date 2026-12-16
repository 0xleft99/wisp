//! Thread-affine Servo host. Frames are presented to an offscreen surface only.
mod profile;
pub use profile::validate_profile;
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

#[derive(Default)]
struct State {
    fixture_screen: Option<servo::ScreenGeometry>,
    frames: Cell<u64>,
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
        self.history.set(entries.len());
        self.record(PageEvent::History {
            entries: entries.len(),
            current,
        });
    }
    fn notify_url_changed(&self, _: WebView, _: Url) {
        self.record(PageEvent::UrlChanged);
    }
    fn notify_new_frame_ready(&self, _: WebView) {
        self.dirty.set(true);
    }
    fn notify_load_status_changed(&self, _: WebView, status: LoadStatus) {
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
        *self.failure.borrow_mut() = Some(reason);
    }
    fn notify_closed(&self, _: WebView) {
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
            self.pending_document.set(true);
            self.documents.set(self.documents.get() + 1);
            if request.is_redirect {
                self.redirects.set(self.redirects.get() + 1);
            }
            self.record(PageEvent::DocumentRequest {
                redirect: request.is_redirect,
            });
        }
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
        let (tx, wakes) = mpsc::sync_channel(1);
        let mut builder = ServoBuilder::default();
        if let Some(p) = profile {
            builder = builder.preferences(profile::preferences(p));
        }
        let servo = builder.event_loop_waker(Box::new(Wake(tx.clone()))).build();
        let health = Rc::new(BackendHealth::default());
        servo.set_delegate(health.clone());
        Ok(Self {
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
        let fixture = self.fixture.as_ref();
        if !self.permits(&url) && url.as_str() != "about:blank" {
            return Err("loopback fixture only".into());
        }
        let v = fixture.map(|f| &f.viewport);
        let d = v.and_then(|v| v.device_scale_factor).unwrap_or(1.0);
        let width = (v.and_then(|v| v.width).unwrap_or(width) as f32 * d).round() as u32;
        let height = (v.and_then(|v| v.height).unwrap_or(height) as f32 * d).round() as u32;
        let ctx = Rc::new(
            SoftwareRenderingContext::new((width, height).into())
                .map_err(|e| format!("software context: {e:?}"))?,
        );
        ctx.make_current().map_err(|e| format!("activate: {e:?}"))?;
        let state = Rc::new(State {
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
        })
    }
    pub fn spin(&self) -> Result<()> {
        self.health.check()?;
        self.servo.spin_event_loop();
        self.health.check()
    }
    pub fn park(&self, limit: Duration) {
        let _ = self.wakes.recv_timeout(limit);
    }
}
impl Tab {
    pub fn tick(&self) -> Result<()> {
        if let Some(e) = self.state.failure.borrow().as_ref() {
            return Err(e.clone());
        }
        if self.state.dirty.replace(false) {
            let ctx = self.view.rendering_context();
            ctx.make_current().map_err(|e| format!("current: {e:?}"))?;
            self.view.paint();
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
        if self.state.history.get() <= 1 {
            return Ok(());
        }
        self.view.clear_session_history();
        self.until(host, end, "clear history", || {
            (self.state.history.get() == 1).then_some(())
        })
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
    pub fn eval(&self, host: &Host, deadline: Instant, script: &str) -> Result<JSValue> {
        let epoch = self.evaluation_epoch().ok_or(NAVIGATION_CHANGED)?;
        let (tx, rx) = mpsc::channel();
        self.evaluate(script, move |r| {
            let _ = tx.send(r);
        });
        self.until(host, deadline, "evaluate", || {
            if self.evaluation_epoch() != Some(epoch) {
                return Some(Err(NAVIGATION_CHANGED.into()));
            }
            rx.try_recv().ok()
        })?
    }
}

impl Tab {
    /// Return synchronous values in the evaluator callback. Only a genuinely
    /// suspended expression needs a temporary slot for its eventual result.
    pub fn json(
        &self,
        host: &Host,
        deadline: Instant,
        expression: &str,
    ) -> Result<serde_json::Value> {
        self.evaluate_json(host, deadline, expression, false)
    }

    pub fn wait_for_document(&self, host: &Host, deadline: Instant) -> Result<()> {
        self.until(host, deadline, "document replacement", || {
            self.evaluation_epoch().map(|_| ())
        })
    }

    pub fn predicate(&self, host: &Host, deadline: Instant, expression: &str) -> Result<bool> {
        self.evaluate_json(host, deadline, expression, true)?
            .as_bool()
            .ok_or_else(|| "invalid predicate result".to_owned())
    }

    fn evaluate_json(
        &self,
        host: &Host,
        deadline: Instant,
        expression: &str,
        predicate: bool,
    ) -> Result<serde_json::Value> {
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
                    "if (Object.getOwnPropertyDescriptor(globalThis,'{key}')?.value?.owner==='{key}') delete globalThis.{key}"
                );
                self.evaluate(&cleanup, |_| {});
            }
        };
        let first = match self.eval(host, deadline, &script) {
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
        let result = (|| loop {
            if Instant::now() >= deadline {
                return Err("timeout: promise".into());
            }
            // Never read a suspended expression's slot in another realm.
            if self.evaluation_epoch() != Some(epoch) {
                return Err(NAVIGATION_CHANGED.into());
            }
            let value = self.eval(host, deadline, &read)?;
            match value {
                JSValue::String(s) => return decode_envelope(&s),
                JSValue::Null => host.park(
                    Duration::from_millis(5)
                        .min(deadline.saturating_duration_since(Instant::now())),
                ),
                _ => return Err("missing result slot".into()),
            }
        })();
        if result.is_err() {
            discard();
        }
        result
    }
}

fn decode_envelope(s: &str) -> Result<serde_json::Value> {
    let mut envelope: serde_json::Value = serde_json::from_str(s).map_err(|e| e.to_string())?;
    if let Some(error) = envelope.get("error") {
        return Err(format!("JS: {error}"));
    }
    envelope
        .get_mut("value")
        .map(|v| v.take())
        .ok_or_else(|| "invalid result".into())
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
