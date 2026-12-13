//! Long-lived engine host: API handlers attach by session name instead of
//! launching a new `Browser` each time.
//!
//! One [`Slot`] is one cookie jar + one fingerprint + one worker thread.
//! [`Tab`]s on that slot are extra pages: same login state, independent DOM.
//! A second slot is a second runtime (own cookies; fingerprint may differ).
//! Slots still share this process, so two fingerprints take turns on the
//! engine overlay. [`crate::Fleet`] runs each business in its own process.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, OnceLock};

use crate::{
    AsyncBrowser, AsyncRequest, Browser, BrowserBuilder, Cookie, Error, ErrorKind, Fingerprint,
    GotoOptions, HttpResponse, LpFuture, Result,
};

static GLOBAL: OnceLock<Hub> = OnceLock::new();

#[derive(Clone)]
pub struct Hub {
    inner: Arc<Inner>,
}

struct Inner {
    slots: Arc<Mutex<BTreeMap<String, Slot>>>,
    fp_gate: Arc<Mutex<()>>,
}

impl Hub {
    pub fn new() -> Self {
        Self {
            inner: Arc::new(Inner {
                slots: Arc::new(Mutex::new(BTreeMap::new())),
                fp_gate: Arc::new(Mutex::new(())),
            }),
        }
    }

    /// Process-wide host. Login and later “fetch info” attach here.
    pub fn get() -> &'static Hub {
        GLOBAL.get_or_init(Hub::new)
    }

    /// 没有就新开，有就直接用。进程里默认那一份引擎。
    pub fn running() -> Result<Slot> {
        Self::get().session("default")
    }

    pub fn session(&self, name: impl AsRef<str>) -> Result<Slot> {
        self.session_with(name, SlotOpts::default())
    }

    /// Long-lived protocol slot (fingerprint + HTTP, one isolate).
    pub fn protocol(&self, name: impl AsRef<str>) -> Result<Slot> {
        self.session_with(name, SlotOpts::default().protocol(true))
    }

    /// First caller creates the slot (fingerprint / proxy / UA). Later callers
    /// with the same name reuse it; later `opts` are ignored.
    pub fn session_with(&self, name: impl AsRef<str>, opts: SlotOpts) -> Result<Slot> {
        let name = name.as_ref();
        if name.is_empty() {
            return Err(Error {
                kind: ErrorKind::Invalid,
                message: "session name is empty".into(),
            });
        }
        {
            let map = self.inner.slots.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(slot) = map.get(name) {
                return Ok(slot.clone());
            }
        }
        let fp_key = opts.fp_key();
        let browser = opts.builder().spawn()?;
        let slot = Slot {
            name: name.to_string(),
            fp_key,
            browser,
            tabs: Arc::new(Mutex::new(BTreeMap::new())),
            hub: self.inner.clone(),
        };
        let mut map = self.inner.slots.lock().unwrap_or_else(|e| e.into_inner());
        Ok(map.entry(name.to_string()).or_insert(slot).clone())
    }

    pub fn has(&self, name: &str) -> bool {
        self.inner
            .slots
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .contains_key(name)
    }

    pub fn names(&self) -> Vec<String> {
        self.inner
            .slots
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .keys()
            .cloned()
            .collect()
    }

    /// Drop a named session (worker stops). Other sessions stay up.
    pub fn detach(&self, name: &str) {
        self.inner
            .slots
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(name);
    }
}

impl Default for Hub {
    fn default() -> Self {
        Self::new()
    }
}

fn default_fp_key() -> String {
    #[cfg(feature = "fp-win")]
    {
        Fingerprint::chrome_win().as_json()
    }
    #[cfg(not(feature = "fp-win"))]
    {
        Fingerprint::preset("chrome-win").as_json()
    }
}

#[derive(Clone, Debug, Default)]
pub struct SlotOpts {
    pub fingerprint: Option<Fingerprint>,
    pub user_agent: Option<String>,
    pub proxy: Option<String>,
    pub observe: bool,
    pub protocol: bool,
}

impl SlotOpts {
    pub fn fingerprint(mut self, fp: Fingerprint) -> Self {
        self.fingerprint = Some(fp);
        self
    }

    pub fn user_agent(mut self, ua: impl Into<String>) -> Self {
        self.user_agent = Some(ua.into());
        self
    }

    pub fn proxy(mut self, proxy: impl Into<String>) -> Self {
        self.proxy = Some(proxy.into());
        self
    }

    pub fn observe(mut self, on: bool) -> Self {
        self.observe = on;
        self
    }

    /// Fingerprint + HTTP, no SPA. Use for 半协议 workers.
    pub fn protocol(mut self, on: bool) -> Self {
        self.protocol = on;
        self
    }

    fn fp_key(&self) -> String {
        match &self.fingerprint {
            Some(fp) => fp.as_json(),
            None => default_fp_key(),
        }
    }

    fn builder(&self) -> BrowserBuilder {
        let mut b = Browser::defaults();
        if let Some(fp) = self.fingerprint.clone() {
            b = b.fingerprint(fp);
        }
        if let Some(ua) = &self.user_agent {
            b = b.user_agent(ua);
        }
        if let Some(p) = &self.proxy {
            b = b.proxy(p);
        }
        if self.observe {
            b = b.observe(true);
        }
        if self.protocol {
            b = b.protocol();
        }
        b
    }
}

/// One cookie jar + fingerprint + worker. Extra [`Tab`]s share the jar.
#[derive(Clone)]
pub struct Slot {
    name: String,
    fp_key: String,
    browser: AsyncBrowser,
    tabs: Arc<Mutex<BTreeMap<String, u32>>>,
    hub: Arc<Inner>,
}

impl Slot {
    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn fingerprint_key(&self) -> &str {
        &self.fp_key
    }

    pub fn browser(&self) -> &AsyncBrowser {
        &self.browser
    }

    /// Get or create a named tab. Same name → same page (DOM kept).
    pub fn tab(&self, name: impl AsRef<str>) -> Result<Tab> {
        let name = name.as_ref();
        if name.is_empty() {
            return Err(Error {
                kind: ErrorKind::Invalid,
                message: "tab name is empty".into(),
            });
        }
        {
            let tabs = self.tabs.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(&id) = tabs.get(name) {
                return Ok(self.make_tab(name, id));
            }
        }
        let id = self
            .on_browser(|b| {
                b.new_page()?;
                current_page_id(b)
            })
            .block()?;
        let mut tabs = self.tabs.lock().unwrap_or_else(|e| e.into_inner());
        let id = *tabs.entry(name.to_string()).or_insert(id);
        Ok(self.make_tab(name, id))
    }

    /// Always a new unnamed page on this session.
    pub fn open_tab(&self) -> Result<Tab> {
        let id = self
            .on_browser(|b| {
                b.new_page()?;
                current_page_id(b)
            })
            .block()?;
        let name = format!("#{id}");
        self.tabs
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(name.clone(), id);
        Ok(self.make_tab(&name, id))
    }

    pub fn add_cookies(
        &self,
        domain: impl Into<String>,
        cookies: serde_json::Value,
    ) -> LpFuture<()> {
        self.browser.add_cookies(domain, cookies)
    }

    pub fn replace_cookies(
        &self,
        domain: impl Into<String>,
        cookies: serde_json::Value,
    ) -> LpFuture<()> {
        self.browser.replace_cookies(domain, cookies)
    }

    pub fn reset_identity(&self) -> LpFuture<()> {
        self.browser.reset_identity()
    }

    pub fn cookies(&self) -> LpFuture<String> {
        self.browser.cookies()
    }

    pub fn cookie_list(&self) -> LpFuture<Vec<Cookie>> {
        self.browser.cookie_list()
    }

    pub fn get(&self, url: impl Into<String>) -> LpFuture<HttpResponse> {
        self.browser.get(url)
    }

    pub fn post(&self, url: impl Into<String>) -> AsyncRequest {
        self.browser.post(url)
    }

    pub fn req(&self, method: impl Into<String>, url: impl Into<String>) -> AsyncRequest {
        self.browser.req(method, url)
    }

    fn make_tab(&self, name: &str, id: u32) -> Tab {
        Tab {
            slot: self.clone(),
            name: name.to_string(),
            page_id: id,
        }
    }

    fn on_browser<T, F>(&self, f: F) -> LpFuture<T>
    where
        T: Send + 'static,
        F: FnOnce(&mut Browser) -> Result<T> + Send + 'static,
    {
        let fp = self.fp_key.clone();
        let gate = self.hub.fp_gate.clone();
        let slots = self.hub.slots.clone();
        self.browser.run(move |b| {
            let need_lock = slots
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .values()
                .any(|s| s.fp_key != fp);
            if need_lock {
                let _g = gate.lock().unwrap_or_else(|e| e.into_inner());
                f(b)
            } else {
                f(b)
            }
        })
    }
}

/// One page in a [`Slot`]. Navigating it does not replace sibling tabs.
#[derive(Clone)]
pub struct Tab {
    slot: Slot,
    name: String,
    page_id: u32,
}

impl Tab {
    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn page_id(&self) -> u32 {
        self.page_id
    }

    pub fn slot(&self) -> &Slot {
        &self.slot
    }

    pub fn run<T, F>(&self, f: F) -> LpFuture<T>
    where
        T: Send + 'static,
        F: FnOnce(&mut Browser) -> Result<T> + Send + 'static,
    {
        let id = self.page_id;
        self.slot.on_browser(move |b| {
            b.focus_page_id(id)?;
            f(b)
        })
    }

    pub fn open(&self, url: impl Into<String>) -> LpFuture<()> {
        let url = url.into();
        self.run(move |b| b.open(&url))
    }

    pub fn open_with(&self, url: impl Into<String>, opts: GotoOptions) -> LpFuture<()> {
        let url = url.into();
        self.run(move |b| b.open_with(&url, opts))
    }

    pub fn url(&self) -> LpFuture<String> {
        self.run(|b| b.url())
    }

    pub fn is_blank(&self) -> LpFuture<bool> {
        self.run(|b| Ok(b.is_blank()))
    }

    pub fn origin_ready(&self, site: impl Into<String>) -> LpFuture<bool> {
        let site = site.into();
        self.run(move |b| Ok(b.origin_ready(&site)))
    }

    pub fn ensure_origin(&self, site: impl Into<String>) -> LpFuture<bool> {
        let site = site.into();
        self.run(move |b| b.ensure_origin(&site))
    }

    pub fn ensure_origin_html(
        &self,
        site: impl Into<String>,
        html: impl Into<String>,
    ) -> LpFuture<bool> {
        let site = site.into();
        let html = html.into();
        self.run(move |b| b.ensure_origin_html(&site, &html))
    }

    pub fn document_cookie(&self, name: impl Into<String>) -> LpFuture<Option<String>> {
        let name = name.into();
        self.run(move |b| b.document_cookie(&name))
    }

    pub fn title(&self) -> LpFuture<String> {
        self.run(|b| b.title())
    }

    pub fn html(&self) -> LpFuture<String> {
        self.run(|b| b.html())
    }

    pub fn eval(&self, script: impl Into<String>) -> LpFuture<String> {
        let script = script.into();
        self.run(move |b| b.eval(&script))
    }

    pub fn eval_json(&self, script: impl Into<String>) -> LpFuture<String> {
        let script = script.into();
        self.run(move |b| b.eval_json(&script))
    }

    pub fn click(&self, selector: impl Into<String>) -> LpFuture<()> {
        let selector = selector.into();
        self.run(move |b| b.click(&selector))
    }

    pub fn fill(&self, selector: impl Into<String>, text: impl Into<String>) -> LpFuture<()> {
        let selector = selector.into();
        let text = text.into();
        self.run(move |b| b.fill(&selector, &text))
    }

    pub fn wait_selector(&self, selector: impl Into<String>, timeout_ms: u32) -> LpFuture<()> {
        let selector = selector.into();
        self.run(move |b| b.wait_selector(&selector, timeout_ms))
    }

    pub fn wait_visible(&self, q: impl Into<String>, timeout_ms: u32) -> LpFuture<()> {
        let q = q.into();
        self.run(move |b| b.wait_visible(q.as_str(), timeout_ms))
    }

    pub fn add_cookies(
        &self,
        domain: impl Into<String>,
        cookies: serde_json::Value,
    ) -> LpFuture<()> {
        self.slot.add_cookies(domain, cookies)
    }

    pub fn replace_cookies(
        &self,
        domain: impl Into<String>,
        cookies: serde_json::Value,
    ) -> LpFuture<()> {
        self.slot.replace_cookies(domain, cookies)
    }

    pub fn reset_identity(&self) -> LpFuture<()> {
        self.slot.reset_identity()
    }

    pub fn get(&self, url: impl Into<String>) -> LpFuture<HttpResponse> {
        self.slot.get(url)
    }

    pub fn post(&self, url: impl Into<String>) -> AsyncRequest {
        self.slot.post(url)
    }

    pub fn req(&self, method: impl Into<String>, url: impl Into<String>) -> AsyncRequest {
        self.slot.req(method, url)
    }

    pub fn close(&self) -> LpFuture<()> {
        let name = self.name.clone();
        let tabs = self.slot.tabs.clone();
        self.run(move |b| {
            b.close_page()?;
            tabs.lock().unwrap_or_else(|e| e.into_inner()).remove(&name);
            Ok(())
        })
    }
}

fn current_page_id(b: &mut Browser) -> Result<u32> {
    b.page_list()?.last().map(|p| p.id).ok_or_else(|| Error {
        kind: ErrorKind::NoPage,
        message: "no page after new_page".into(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(feature = "fp-win")]
    #[test]
    fn opts_fp_key_stable() {
        let a = SlotOpts::default().fp_key();
        let b = SlotOpts::default()
            .fingerprint(Fingerprint::chrome_win())
            .fp_key();
        assert_eq!(a, b);
        let c = SlotOpts::default()
            .fingerprint(Fingerprint::chrome_win_laptop())
            .fp_key();
        assert_ne!(a, c);
    }

    #[test]
    fn empty_names_rejected() {
        let hub = Hub::new();
        assert!(hub.session("").is_err());
    }
}
