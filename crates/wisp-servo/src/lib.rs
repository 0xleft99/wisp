//! Thread-affine Servo host. Frames are presented to an offscreen surface only.
use servo::{
    DevicePoint, EventLoopWaker, InputEvent, Key, KeyState, KeyboardEvent, LoadStatus, MouseButton,
    MouseButtonAction, MouseButtonEvent, MouseMoveEvent, RenderingContext, Servo, ServoBuilder,
    SoftwareRenderingContext, WebResourceLoad, WebView, WebViewBuilder, WebViewDelegate,
};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    sync::mpsc::{self, Receiver, SyncSender},
    time::{Duration, Instant},
};
use url::Url;

pub type Result<T> = std::result::Result<T, String>;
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
    frames: Cell<u64>,
    complete: Cell<u64>,
    dirty: Cell<bool>,
    requests: Cell<u64>,
    failure: RefCell<Option<String>>,
}
impl WebViewDelegate for State {
    fn notify_new_frame_ready(&self, _: WebView) {
        self.dirty.set(true);
    }
    fn notify_load_status_changed(&self, _: WebView, status: LoadStatus) {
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
    fn load_web_resource(&self, _: WebView, _load: WebResourceLoad) {
        self.requests.set(self.requests.get() + 1);
    }
}

pub struct Host {
    servo: Servo,
    wakes: Receiver<()>,
    tx: SyncSender<()>,
    cancel: RefCell<Option<std::sync::Arc<std::sync::atomic::AtomicBool>>>,
}
pub struct Tab {
    view: WebView,
    state: Rc<State>,
}
impl Host {
    pub fn start() -> Self {
        if rustls::crypto::CryptoProvider::get_default().is_none() {
            let _ = rustls::crypto::aws_lc_rs::default_provider().install_default();
        }
        let (tx, wakes) = mpsc::sync_channel(1);
        let servo = ServoBuilder::default()
            .event_loop_waker(Box::new(Wake(tx.clone())))
            .build();
        Self {
            servo,
            wakes,
            tx,
            cancel: Default::default(),
        }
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
        let ctx = Rc::new(
            SoftwareRenderingContext::new((width, height).into())
                .map_err(|e| format!("software context: {e:?}"))?,
        );
        ctx.make_current().map_err(|e| format!("activate: {e:?}"))?;
        let state = Rc::new(State::default());
        let view = WebViewBuilder::new(&self.servo, ctx)
            .delegate(state.clone())
            .url(url)
            .build();
        view.show();
        Ok(Tab { view, state })
    }
    pub fn spin(&self) {
        self.servo.spin_event_loop();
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
        self.view.load(url);
    }
    pub fn evaluate(&self, script: &str, done: impl FnOnce(Result<JSValue>) + 'static) {
        self.view
            .evaluate_javascript(script, move |r| done(r.map_err(|e| format!("JS: {e:?}"))));
    }
    pub fn click(&self, x: f32, y: f32) {
        let point = DevicePoint::new(x, y).into();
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
        for state in [KeyState::Down, KeyState::Up] {
            self.view
                .notify_input_event(InputEvent::Keyboard(KeyboardEvent::from_state_and_key(
                    state,
                    Key::Character(c.to_string()),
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
            host.spin();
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
        let (tx, rx) = mpsc::channel();
        self.evaluate(script, move |r| {
            let _ = tx.send(r);
        });
        self.until(host, deadline, "evaluate", || rx.try_recv().ok())?
    }
}

impl Tab {
    /// Servo serializes a returned Promise as an object. Bridge its settlement explicitly.
    pub fn json(
        &self,
        host: &Host,
        deadline: Instant,
        expression: &str,
    ) -> Result<serde_json::Value> {
        use std::sync::atomic::{AtomicU64, Ordering};
        static SEQ: AtomicU64 = AtomicU64::new(1);
        let key = format!("__wisp_result_{}", SEQ.fetch_add(1, Ordering::Relaxed));
        let script = format!(
            r#"(() => {{
            const k='{key}';
            if (k in globalThis) throw Error("result slot in use");
            const box={{result:null}};
            Object.defineProperty(globalThis,k,{{value:box,configurable:true}});
            (async()=>{{
                try {{
                    const v=await ({expression}
                    );
                    box.result=JSON.stringify({{value:v===undefined?null:v}});
                }} catch (e) {{
                    box.result=JSON.stringify({{error:String(e)}});
                }}
            }})();
        }})()"#
        );
        let epoch = self.completed();
        self.eval(host, deadline, &script)?;
        let read = format!("globalThis.{key}?.result");
        let result = (|| loop {
            if Instant::now() >= deadline {
                return Err("timeout: promise".into());
            }
            let value = self.eval(host, deadline, &read)?;
            if self.completed() != epoch {
                return Err("navigation replaced evaluation".into());
            }
            match value {
                JSValue::String(s) => {
                    let mut envelope: serde_json::Value =
                        serde_json::from_str(&s).map_err(|e| e.to_string())?;
                    if let Some(error) = envelope.get("error") {
                        return Err(format!("JS: {error}"));
                    }
                    return envelope
                        .get_mut("value")
                        .map(|v| v.take())
                        .ok_or_else(|| "invalid result".into());
                }
                JSValue::Null => host.park(
                    Duration::from_millis(5)
                        .min(deadline.saturating_duration_since(Instant::now())),
                ),
                _ => return Err("missing result slot".into()),
            }
        })();
        if self.completed() == epoch {
            self.evaluate(&format!("delete globalThis.{key}"), |_| {});
        }
        result
    }
}
pub use servo::JSValue;
