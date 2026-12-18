//! Wisp: Rust automation over an embedded, headless Servo runtime.
//! One Browser owns multiple pages. Each page is addressed by a stable ID.
mod api;
mod batch;
mod capture;
mod extract;
mod http;
mod locator;
mod mode;
mod pool;
mod read;
mod storage;
mod wait;
pub use api::{AsyncSession, Link};
pub use batch::Batch;
pub use capture::{Capture, Snapshot};
pub use extract::{Extract, Extraction, Field, field_value};
pub use http::{Http, Request};
pub use mode::{Blocking, Deferred, Mode};
pub use pool::WorkerPool;
pub use read::ReadOptions;
pub use storage::{Cookies, Storage};
pub use wait::Wait;
pub use wisp_derive::Extract;
mod task;
pub use locator::{AsyncLocator, By, Element, Locator};
use serde::de::DeserializeOwned;
pub use serde_json::{Value, json};
use std::{ops::Deref, time::Duration};
pub use task::Task;
pub use wisp_core::*;
use wisp_runtime::{Command, Output, Runtime};

#[derive(Default, Clone)]
pub struct BrowserBuilder(Config, Option<Box<Fingerprint>>);
impl BrowserBuilder {
    /// Restrict this engine to HTTP loopback compatibility fixtures.
    pub fn fingerprint(mut self, profile: Fingerprint) -> Self {
        self.1 = Some(Box::new(profile));
        self
    }
    pub fn viewport(mut self, width: u32, height: u32) -> Self {
        self.0.width = width;
        self.0.height = height;
        self
    }
    pub fn timeout(mut self, value: Duration) -> Self {
        self.0.timeout = value;
        self
    }
    pub fn timeout_ms(self, ms: u32) -> Self {
        self.timeout(Duration::from_millis(ms.into()))
    }
    pub fn launch(self) -> Result<Browser> {
        let runtime = Runtime::start_with_profile(self.0, self.1)?;
        Ok(Browser(Page::create(runtime).block()?))
    }
    pub fn spawn(self) -> Result<AsyncBrowser> {
        Ok(AsyncBrowser(self.launch()?.0.as_async()))
    }
    pub fn open(self, url: &str) -> Result<Browser> {
        let b = self.launch()?;
        b.open(url)?;
        Ok(b)
    }
}
pub struct Browser(Page);
impl Browser {
    pub fn builder() -> BrowserBuilder {
        BrowserBuilder::default()
    }
    pub fn defaults() -> BrowserBuilder {
        Self::builder()
    }
    pub fn launch() -> Result<Self> {
        Self::defaults().launch()
    }
    pub fn new() -> Result<Self> {
        Self::launch()
    }
    pub fn spawn() -> Result<AsyncBrowser> {
        Self::defaults().spawn()
    }
    pub fn new_page(&self) -> Result<Page> {
        Page::create(self.0.runtime.clone()).block()
    }
    pub fn page_count(&self) -> Result<usize> {
        decode(self.0.as_async().request(Command::Count, 0).block()?)
    }
    pub fn capabilities(&self) -> Capabilities {
        api::capabilities()
    }
}
impl Deref for Browser {
    type Target = Page;
    fn deref(&self) -> &Page {
        &self.0
    }
}
#[derive(Clone)]
pub struct AsyncBrowser(AsyncPage);
impl Deref for AsyncBrowser {
    type Target = AsyncPage;
    fn deref(&self) -> &AsyncPage {
        &self.0
    }
}
impl AsyncBrowser {
    pub fn new_page(&self) -> Task<AsyncPage> {
        Page::create(self.0.0.runtime.clone()).map(|p| Ok(p.as_async()))
    }
}

#[derive(Clone)]
pub struct Page {
    _lease: std::sync::Arc<wisp_runtime::Lease>,
    runtime: Runtime,
    id: PageId,
}
impl Page {
    fn create(runtime: Runtime) -> Task<Self> {
        let lease = runtime.lease();
        let pending = runtime.send(
            PageId(0),
            Command::Create(std::sync::Arc::downgrade(&lease)),
            runtime.timeout(),
        );
        Task::new(async move {
            let id = pending
                .await?
                .as_u64()
                .ok_or_else(|| Error::new(ErrorKind::Internal, "invalid page id"))?;
            Ok(Self {
                runtime,
                id: PageId(id),
                _lease: lease,
            })
        })
    }
    pub fn id(&self) -> PageId {
        self.id
    }
    pub fn as_async(&self) -> AsyncPage {
        AsyncPage(self.clone())
    }
    pub fn find(&self, by: impl Into<By>) -> Locator {
        Locator::new(self.as_async(), by.into())
    }
    pub fn locator(&self, by: impl Into<By>) -> Locator {
        self.find(by)
    }
    pub fn find_all(&self, sel: &str) -> Result<Vec<Element>> {
        self.as_async().find_all(sel).block()
    }
    pub fn evaluate<T: DeserializeOwned>(&self, expr: &str) -> Result<T> {
        decode(
            self.as_async()
                .request(Command::Evaluate(expr.to_owned()), 0)
                .block()?,
        )
    }
    pub fn session(&self) -> Session {
        Session(self.clone())
    }
}
fn decode<T: DeserializeOwned>(v: Value) -> Result<T> {
    serde_json::from_value(v).map_err(|e| Error::new(ErrorKind::Eval, e.to_string()))
}
#[derive(Clone)]
pub struct AsyncPage(Page);
impl AsyncPage {
    fn request(&self, cmd: Command, ms: u32) -> Task<Value> {
        self.native(cmd, ms).map(Output::json)
    }
    fn capture_task(&self, js: String) -> Task<Document> {
        self.native(Command::Capture(js), 0)
            .map(|output| match output {
                Output::Document(doc) => Ok(doc),
                other => decode(other.json()?),
            })
    }
    fn passive_read(&self, url: &str, required: &[&str], snapshot: String) -> Task<DocumentRead> {
        self.read_task(
            Command::OpenDocument {
                url: url.to_owned(),
                snapshot,
                required: required.iter().map(|item| (*item).to_owned()).collect(),
            },
            0,
        )
    }
    fn read_task(&self, cmd: Command, ms: u32) -> Task<DocumentRead> {
        self.native(cmd, ms).map(|output| match output {
            Output::Read(read) => Ok(*read),
            other => decode(other.json()?),
        })
    }
    fn wait_dom(&self, s: &str, ms: u32) -> Task<()> {
        self.request(Command::WaitDom(s.into()), ms).map(decode)
    }
    fn native(&self, cmd: Command, ms: u32) -> Task<Output> {
        let timeout = if ms == 0 {
            self.0.runtime.timeout()
        } else {
            Duration::from_millis(ms.into())
        };
        let page = self.0.clone();
        let runtime = &page.runtime;
        let pending = runtime.send_native(self.0.id, cmd, timeout);
        Task::new(async move {
            let result = pending.await;
            drop(page);
            result
        })
    }
    pub fn evaluate<T: DeserializeOwned + 'static>(&self, expr: &str) -> Task<T> {
        self.request(Command::Evaluate(expr.into()), 0).map(decode)
    }
    pub fn locator(&self, by: impl Into<By>) -> locator::AsyncLocator {
        self.find(by)
    }
}

// Blocking methods use exactly the same task and error path as the async API.
macro_rules! page_methods {
    ($($method:ident($($arg:ident : $ty:ty),*) -> $ret:ty |$page:ident| $body:expr; )*)=>{
        impl AsyncPage{$(pub fn $method(&self,$($arg:$ty),*)->Task<$ret>{let $page=self; $body})*}
        impl Page{$(pub fn $method(&self,$($arg:$ty),*)->Result<$ret>{self.as_async().$method($($arg),*).block()})*}
    }
}
page_methods! {
    semantic()->Vec<Node> |p| p.capture().semantic().send().map(|doc|Ok(doc.nodes));
    actions()->Vec<Node> |p| p.capture().actions();
    markdown()->String |p| p.capture().markdown().send().map(|doc|Ok(doc.markdown));
    visible_text()->String |p| p.capture().text().send().map(|doc|Ok(doc.text));
    status()->Option<u16> |p| p.last_nav().map(|n|Ok(n.status));
    http_success()->bool |p| p.last_nav().map(|n|Ok(n.disposition()==NavigationStatus::Document));
    has_content()->bool |p| p.page_result().map(|r|Ok(r.is_content()));
    exists(selector:&str)->bool |p| p.find(selector).exists();
    text(selector:&str)->String |p| p.find(selector).text();
    attr(selector:&str,key:&str)->Option<String> |p| p.find(selector).attr(key);
    images()->Vec<String> |p| p.evaluate("Array.from(document.images,e=>e.src)");
    links()->Vec<Link> |p| p.evaluate("Array.from(document.links,e=>({text:e.innerText||'',href:e.href}))");
    open(url:&str)->() |p| p.request(Command::Navigate(url.into(),None),0).map(decode);
    close()->() |p| p.request(Command::Close,0).map(decode);
    press(key:&str)->() |p| p.request(Command::Press(key.into()),0).map(decode);
    title()->String |p| p.evaluate("document.title");
    url()->String |p| p.evaluate("location.href");
    html()->String |p| p.evaluate("document.documentElement.outerHTML");
    body_text()->String |p| p.evaluate("document.body?.innerText??''");
    eval_value(expr:&str)->Value |p| p.evaluate(expr);
    eval_json(expr:&str)->String |p| p.eval_value(expr).map(|v|Ok(v.to_string()));
    eval(expr:&str)->String |p| p.eval_value(expr).map(|v|Ok(match v{Value::String(s)=>s,_=>v.to_string()}));
    wait_selector(selector:&str,ms:u32)->() |p| p.wait_dom(&format!("!!document.querySelector({})",json!(selector)),ms);
    wait_script(expr:&str,ms:u32)->() |p| p.request(Command::Wait(expr.into()),ms).map(decode);
    click(selector:&str)->() |p| p.locator(selector).click();
    fill(selector:&str,value:&str)->() |p| p.locator(selector).fill(value);
    document()->Document |p| p.capture_task(include_str!("document.js").into());
    open_document(url:&str,required:&[&str])->DocumentRead |p| p.passive_read(url,required,include_str!("document.js").into());
    page_result()->PageResult |p| p.request(Command::PageResult(include_str!("document.js").into()),0).map(decode);
    open_result(url:&str)->PageResult |p| p.request(Command::Navigate(url.into(),Some(include_str!("document.js").into())),0).map(decode);
    last_nav()->Nav |p| p.native(Command::Navigation,0).map(|o|match o{Output::Navigation(v)=>Ok(v),v=>decode(v.json()?)});
    drain_events()->EventBatch |p| p.native(Command::Events,0).map(|o|match o{Output::Events(v)=>Ok(v),v=>decode(v.json()?)});
    clear_history()->() |p| p.request(Command::ClearHistory,0).map(decode);
    wait_title(needle:&str,ms:u32)->() |p| p.wait_dom(&format!("document.title.includes({})",json!(needle)),ms);
    wait_url(needle:&str,ms:u32)->() |p| p.wait_script(&format!("location.href.includes({})",json!(needle)),ms);
    scroll_by(x:i32,y:i32)->() |p| p.evaluate(&format!("window.scrollBy({x},{y})"));
    request_count()->u64 |p| p.request(Command::RequestCount,0).map(decode);
}

/// Document-bound network and storage, not a separate HTTP implementation.
pub struct Session(Page);
impl Session {
    pub fn get(&self, url: &str) -> Result<Response> {
        self.0.evaluate(&format!("(async()=>{{const r=await fetch({});return {{url:r.url,status:r.status,body:await r.text()}}}})()",json!(url)))
    }
    pub fn cookies(&self) -> Result<String> {
        self.0.evaluate("document.cookie")
    }
    pub fn set_cookie(&self, cookie: &str) -> Result<()> {
        self.0
            .evaluate(&format!("void(document.cookie={})", json!(cookie)))
    }
    pub fn set_storage(&self, key: &str, value: &str) -> Result<()> {
        self.0.evaluate(&format!(
            "localStorage.setItem({},{})",
            json!(key),
            json!(value)
        ))
    }
    pub fn storage(&self, key: &str) -> Result<Option<String>> {
        self.0
            .evaluate(&format!("localStorage.getItem({})", json!(key)))
    }
}

#[cfg(doctest)]
#[doc = include_str!("../../../.agents/skills/wisp/SKILL.md")]
pub struct SkillContract;
