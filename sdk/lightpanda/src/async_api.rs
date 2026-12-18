use std::future::Future;
use std::path::PathBuf;
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, Condvar, Mutex};
use std::task::{Context, Poll, RawWaker, RawWakerVTable, Waker};
use std::thread;

use crate::{
    builder_from_session_json, Browser, BrowserBuilder, By, Captcha, Clip, Cookie, CookieInput,
    DownloadTask, Elem, Error, ErrorKind, FetchOptions, Fingerprint, FrameInfo, GotoOptions, Hook,
    HookHit, HookRule, HttpRecord, HttpResponse, HttpSpec, ImageInfo, MediaInfo, Modify, Multipart,
    Nav, PageInfo, PageView, Patch, PendingRequest, Rel, Rename, Result, StorageKind, StreamEvent,
    WaitUntil,
};

enum Job {
    Work(Box<dyn FnOnce(&mut Browser) + Send>),
    Stop,
}

struct Shared {
    tx: Mutex<Option<mpsc::Sender<Job>>>,
    join: Mutex<Option<thread::JoinHandle<()>>>,
    worker: std::thread::ThreadId,
}

impl Drop for Shared {
    fn drop(&mut self) {
        if let Some(tx) = self.tx.lock().unwrap_or_else(|e| e.into_inner()).take() {
            let _ = tx.send(Job::Stop);
        }
        let handle = self.join.lock().unwrap_or_else(|e| e.into_inner()).take();
        if std::thread::current().id() == self.worker {
            if let Some(handle) = handle {
                std::mem::forget(handle);
            }
            return;
        }
        if let Some(handle) = handle {
            let _ = handle.join();
        }
    }
}

/// `Send` handle. The engine stays on one worker thread (V8 affinity).
/// `.await` it, or call `.block()` for sync style.
#[derive(Clone)]
pub struct AsyncBrowser {
    inner: Arc<Shared>,
}

impl AsyncBrowser {
    pub fn spawn() -> Result<Self> {
        Browser::defaults().spawn()
    }

    pub fn locator(&self, q: impl Into<By>) -> Locator {
        Locator {
            page: self.clone(),
            by: q.into(),
        }
    }

    pub fn run<T, F>(&self, f: F) -> LpFuture<T>
    where
        T: Send + 'static,
        F: FnOnce(&mut Browser) -> Result<T> + Send + 'static,
    {
        submit(self, f)
    }

    pub fn set_wait_ms(&self, wait_ms: u32) -> LpFuture<()> {
        self.run(move |b| b.set_wait_ms(wait_ms))
    }

    pub fn set_user_agent(&self, ua: impl Into<String>) -> LpFuture<()> {
        let ua = ua.into();
        self.run(move |b| b.set_user_agent(&ua))
    }

    pub fn set_fingerprint(&self, fingerprint: Fingerprint) -> LpFuture<()> {
        self.run(move |b| b.set_fingerprint(fingerprint))
    }

    pub fn clear_fingerprint(&self) -> LpFuture<()> {
        self.run(|b| b.clear_fingerprint())
    }

    pub fn add_inject_script(&self, script: impl Into<String>) -> LpFuture<()> {
        let script = script.into();
        self.run(move |b| b.add_inject_script(&script))
    }

    pub fn set_proxy(&self, proxy: Option<String>) -> LpFuture<()> {
        self.run(move |b| b.set_proxy(proxy.as_deref()))
    }

    pub fn set_extra_header(
        &self,
        name: impl Into<String>,
        value: impl Into<String>,
    ) -> LpFuture<()> {
        let name = name.into();
        let value = value.into();
        self.run(move |b| b.set_extra_header(&name, &value))
    }

    pub fn clear_extra_headers(&self) -> LpFuture<()> {
        self.run(|b| b.clear_extra_headers())
    }

    /// Open `url` in the current tab. Protocol fetch is [`Self::get`].
    pub fn open(&self, url: impl Into<String>) -> LpFuture<()> {
        let url = url.into();
        self.run(move |b| b.open(&url))
    }

    pub fn open_with(&self, url: impl Into<String>, opts: GotoOptions) -> LpFuture<()> {
        let url = url.into();
        self.run(move |b| b.open_with(&url, opts))
    }

    pub fn open_until(&self, url: impl Into<String>, wait_until: WaitUntil) -> LpFuture<()> {
        let url = url.into();
        self.run(move |b| b.open_until(&url, wait_until))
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

    pub fn eval_value(&self, script: impl Into<String>) -> LpFuture<serde_json::Value> {
        let script = script.into();
        self.run(move |b| b.eval_value(&script))
    }

    pub fn eval_script(
        &self,
        script: crate::Script,
        arg: serde_json::Value,
    ) -> LpFuture<serde_json::Value> {
        self.run(move |b| b.eval_script(&script, &arg))
    }

    pub fn install(&self, call: crate::Call) -> LpFuture<serde_json::Value> {
        self.run(move |b| b.install(&call))
    }

    #[cfg(feature = "jsrpc")]
    pub fn serve_jsrpc(&self, addr: impl Into<String>) -> LpFuture<crate::JsRpc> {
        let addr = addr.into();
        self.run(move |b| b.serve_jsrpc(&addr))
    }

    #[cfg(feature = "jsrpc")]
    pub fn serve_jsrpc_tls(
        &self,
        addr: impl Into<String>,
        cert_pem: impl Into<String>,
        key_pem: impl Into<String>,
    ) -> LpFuture<crate::JsRpc> {
        let addr = addr.into();
        let cert_pem = cert_pem.into();
        let key_pem = key_pem.into();
        self.run(move |b| b.serve_jsrpc_tls(&addr, &cert_pem, &key_pem))
    }

    #[cfg(feature = "jsrpc")]
    pub fn jsrpc_action(
        &self,
        group: impl Into<String>,
        action: impl Into<String>,
        function_js: impl Into<String>,
    ) -> LpFuture<()> {
        let group = group.into();
        let action = action.into();
        let function_js = function_js.into();
        self.run(move |b| b.jsrpc_action(&group, &action, &function_js))
    }

    pub fn slot(&self, name: impl Into<String>) -> LpFuture<String> {
        let name = name.into();
        self.run(move |b| b.slot(&name))
    }

    pub fn clear_slots(&self, names: Vec<String>) -> LpFuture<()> {
        self.run(move |b| {
            let names: Vec<&str> = names.iter().map(String::as_str).collect();
            b.clear_slots(&names)
        })
    }

    pub fn invoke(&self, method: impl Into<String>) -> LpFuture<bool> {
        let method = method.into();
        self.run(move |b| b.invoke(&method))
    }

    pub fn construct(
        &self,
        ctor: impl Into<String>,
        method: impl Into<String>,
        options: serde_json::Value,
        arg: serde_json::Value,
        hooks: Vec<String>,
    ) -> LpFuture<serde_json::Value> {
        let ctor = ctor.into();
        let method = method.into();
        self.run(move |b| {
            let hooks: Vec<&str> = hooks.iter().map(String::as_str).collect();
            b.construct(&ctor, &method, &options, &arg, &hooks)
        })
    }

    pub fn window_keys(&self) -> LpFuture<Vec<String>> {
        self.run(|b| b.window_keys())
    }

    pub fn wait_selector(&self, selector: impl Into<String>, timeout_ms: u32) -> LpFuture<()> {
        let selector = selector.into();
        self.run(move |b| b.wait_selector(&selector, timeout_ms))
    }

    pub fn wait_script(&self, script: impl Into<String>, timeout_ms: u32) -> LpFuture<()> {
        let script = script.into();
        self.run(move |b| b.wait_script(&script, timeout_ms))
    }

    pub fn wait_function(&self, name: impl Into<String>, timeout_ms: u32) -> LpFuture<()> {
        let name = name.into();
        self.run(move |b| b.wait_function(&name, timeout_ms))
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

    pub fn press(&self, key: impl Into<String>) -> LpFuture<()> {
        let key = key.into();
        self.run(move |b| b.press(&key))
    }

    pub fn press_on(&self, selector: impl Into<String>, key: impl Into<String>) -> LpFuture<()> {
        let selector = selector.into();
        let key = key.into();
        self.run(move |b| b.press_on(&selector, &key))
    }

    pub fn hover(&self, selector: impl Into<String>) -> LpFuture<()> {
        let selector = selector.into();
        self.run(move |b| b.hover(&selector))
    }

    pub fn scroll(&self, selector: Option<String>, x: i32, y: i32) -> LpFuture<()> {
        self.run(move |b| b.scroll(selector.as_deref(), x, y))
    }

    pub fn scroll_by(&self, x: i32, y: i32) -> LpFuture<()> {
        self.run(move |b| b.scroll_by(x, y))
    }

    pub fn scroll_into_view(&self, selector: impl Into<String>) -> LpFuture<()> {
        let selector = selector.into();
        self.run(move |b| b.scroll_into_view(&selector))
    }

    pub fn select(&self, selector: impl Into<String>, value: impl Into<String>) -> LpFuture<()> {
        let selector = selector.into();
        let value = value.into();
        self.run(move |b| b.select(&selector, &value))
    }

    pub fn set_checked(&self, selector: impl Into<String>, checked: bool) -> LpFuture<()> {
        let selector = selector.into();
        self.run(move |b| b.set_checked(&selector, checked))
    }

    pub fn check(&self, selector: impl Into<String>) -> LpFuture<()> {
        let selector = selector.into();
        self.run(move |b| b.check(&selector))
    }

    pub fn uncheck(&self, selector: impl Into<String>) -> LpFuture<()> {
        let selector = selector.into();
        self.run(move |b| b.uncheck(&selector))
    }

    pub fn set_file(&self, selector: impl Into<String>, path: impl Into<String>) -> LpFuture<()> {
        let selector = selector.into();
        let path = path.into();
        self.run(move |b| b.set_file(&selector, path))
    }

    pub fn set_files(&self, selector: impl Into<String>, paths: Vec<String>) -> LpFuture<()> {
        let selector = selector.into();
        self.run(move |b| {
            let refs: Vec<&str> = paths.iter().map(String::as_str).collect();
            b.set_files(&selector, &refs)
        })
    }

    pub fn drag(&self, from: impl Into<String>, to: impl Into<String>) -> LpFuture<()> {
        let from = from.into();
        let to = to.into();
        self.run(move |b| b.drag(&from, &to))
    }

    pub fn rect(&self, selector: impl Into<String>) -> LpFuture<crate::Rect> {
        let selector = selector.into();
        self.run(move |b| b.rect(&selector))
    }

    pub fn drag_by(&self, selector: impl Into<String>, dx: f64, dy: f64) -> LpFuture<()> {
        let selector = selector.into();
        self.run(move |b| b.drag_by(&selector, dx, dy))
    }

    pub fn slide(&self, selector: impl Into<By>, dx: f64) -> LpFuture<()> {
        let selector = selector.into();
        self.run(move |b| b.slide(selector, dx))
    }

    pub fn drag_onto(&self, from: impl Into<String>, to: impl Into<String>) -> LpFuture<()> {
        let from = from.into();
        let to = to.into();
        self.run(move |b| b.drag_onto(&from, &to))
    }

    pub fn set_dialog(&self, accept: bool, prompt: Option<String>) -> LpFuture<()> {
        self.run(move |b| b.set_dialog(accept, prompt.as_deref()))
    }

    pub fn accept_dialog(&self) -> LpFuture<()> {
        self.run(|b| b.accept_dialog())
    }

    pub fn dismiss_dialog(&self) -> LpFuture<()> {
        self.run(|b| b.dismiss_dialog())
    }

    pub fn mouse_move(&self, x: f64, y: f64) -> LpFuture<()> {
        self.run(move |b| b.mouse_move(x, y))
    }

    pub fn mouse_down(&self, x: f64, y: f64) -> LpFuture<()> {
        self.run(move |b| b.mouse_down(x, y))
    }

    pub fn mouse_up(&self, x: f64, y: f64) -> LpFuture<()> {
        self.run(move |b| b.mouse_up(x, y))
    }

    pub fn click_at(&self, x: f64, y: f64) -> LpFuture<()> {
        self.run(move |b| b.click_at(x, y))
    }

    pub fn pump(&self, ms: u32) -> LpFuture<()> {
        self.run(move |b| b.pump(ms))
    }

    pub fn set_resources(&self, resources: crate::Resources) -> LpFuture<()> {
        self.run(move |b| b.set_resources(resources))
    }

    pub fn gc(&self) -> LpFuture<()> {
        self.run(|b| b.gc())
    }

    /// Clear cookies and storage, then `gc`. The document stays.
    pub fn reset_identity(&self) -> LpFuture<()> {
        self.run(|b| b.reset_identity())
    }

    pub fn play(&self, res: crate::HttpResponse) -> LpFuture<crate::Play> {
        self.run(move |b| b.play(&res))
    }

    pub fn play_html(
        &self,
        url: impl Into<String>,
        html: impl Into<String>,
    ) -> LpFuture<crate::Play> {
        let url = url.into();
        let html = html.into();
        self.run(move |b| b.play_html(&url, &html))
    }

    pub fn play_html_with(
        &self,
        url: impl Into<String>,
        html: impl Into<String>,
        opts: crate::PlayOpts,
    ) -> LpFuture<crate::Play> {
        let url = url.into();
        let html = html.into();
        self.run(move |b| b.play_html_with(&url, &html, opts))
    }

    pub fn play_script(
        &self,
        url: impl Into<String>,
        javascript: impl Into<String>,
        opts: crate::PlayOpts,
    ) -> LpFuture<crate::Play> {
        let url = url.into();
        let javascript = javascript.into();
        self.run(move |b| b.play_script(&url, &javascript, opts))
    }

    pub fn play_until(
        &self,
        res: crate::HttpResponse,
        until: crate::PlayUntil,
    ) -> LpFuture<crate::Play> {
        self.run(move |b| b.play_until(&res, until))
    }

    pub fn drop_page(&self) -> LpFuture<()> {
        self.run(|b| b.drop_page())
    }

    pub fn heap_stats(&self) -> LpFuture<crate::HeapStats> {
        self.run(|b| b.heap_stats())
    }

    pub fn fetch_bytes(&self, url: impl Into<String>) -> LpFuture<Vec<u8>> {
        let url = url.into();
        self.run(move |b| b.fetch_bytes(&url))
    }

    pub fn fetch_bytes_with(
        &self,
        url: impl Into<String>,
        opts: FetchOptions,
    ) -> LpFuture<Vec<u8>> {
        let url = url.into();
        self.run(move |b| b.fetch_bytes_with(&url, opts))
    }

    pub fn download(&self, url: impl Into<String>, path: impl Into<String>) -> LpFuture<()> {
        let url = url.into();
        let path = path.into();
        self.run(move |b| b.download(&url, path))
    }

    pub fn download_with(
        &self,
        url: impl Into<String>,
        path: impl Into<String>,
        opts: FetchOptions,
    ) -> LpFuture<()> {
        let url = url.into();
        let path = path.into();
        self.run(move |b| b.download_with(&url, path, opts))
    }

    pub fn download_urls(
        &self,
        urls: Vec<String>,
        dir: impl Into<String>,
    ) -> LpFuture<Vec<PathBuf>> {
        let dir = dir.into();
        self.run(move |b| {
            let refs: Vec<&str> = urls.iter().map(String::as_str).collect();
            b.download_urls(&refs, dir)
        })
    }

    pub fn session_json(&self) -> LpFuture<String> {
        self.run(|b| b.session_json())
    }

    pub fn restore_session(&self, json: impl Into<String>) -> LpFuture<()> {
        let json = json.into();
        self.run(move |b| b.restore_session(&json))
    }

    pub fn save_session(&self, path: impl Into<String>) -> LpFuture<()> {
        let path = path.into();
        self.run(move |b| b.save_session(path))
    }

    pub fn load_session(&self, path: impl Into<String>) -> LpFuture<()> {
        let path = path.into();
        self.run(move |b| b.load_session(path))
    }

    pub fn screenshot(&self, selector: impl Into<String>) -> LpFuture<Vec<u8>> {
        let selector = selector.into();
        self.run(move |b| b.screenshot(&selector))
    }

    pub fn screenshot_clip(&self, clip: Clip) -> LpFuture<Vec<u8>> {
        self.run(move |b| b.screenshot_clip(clip))
    }

    pub fn capture(&self, selector: Option<String>, clip: Option<Clip>) -> LpFuture<Vec<u8>> {
        self.run(move |b| b.capture(selector.as_deref(), clip))
    }

    pub fn capture_alerts(&self) -> LpFuture<()> {
        self.run(|b| b.capture_alerts())
    }

    pub fn alerts(&self) -> LpFuture<Vec<String>> {
        self.run(|b| b.alerts())
    }

    pub fn capture_page_faults(&self) -> LpFuture<()> {
        self.run(|b| b.capture_page_faults())
    }

    pub fn page_faults(&self) -> LpFuture<Vec<crate::PageFault>> {
        self.run(|b| b.page_faults())
    }

    pub fn body_text(&self) -> LpFuture<String> {
        self.run(|b| b.body_text())
    }

    pub fn exists(&self, q: impl Into<By>) -> LpFuture<bool> {
        let by = q.into();
        self.run(move |b| Ok(b.exists(by)))
    }

    pub fn try_click(&self, q: impl Into<By>) -> LpFuture<bool> {
        let by = q.into();
        self.run(move |b| b.try_click(by))
    }

    pub fn click_on(&self, q: impl Into<By>) -> LpFuture<()> {
        let by = q.into();
        self.run(move |b| b.click_on(by))
    }

    pub fn fill_on(&self, q: impl Into<By>, text: impl Into<String>) -> LpFuture<()> {
        let by = q.into();
        let text = text.into();
        self.run(move |b| b.fill_on(by, &text))
    }

    pub fn wait_on(&self, q: impl Into<By>, timeout_ms: u32) -> LpFuture<()> {
        let by = q.into();
        self.run(move |b| b.wait_on(by, timeout_ms))
    }

    pub fn click_text(&self, text: impl Into<String>) -> LpFuture<()> {
        let text = text.into();
        self.run(move |b| b.click_text(&text))
    }

    pub fn click_texts(
        &self,
        texts: impl IntoIterator<Item = impl Into<String>>,
    ) -> LpFuture<String> {
        let texts: Vec<String> = texts.into_iter().map(Into::into).collect();
        self.run(move |b| b.click_texts(texts))
    }

    pub fn click_any(&self, qs: impl IntoIterator<Item = impl Into<By>>) -> LpFuture<String> {
        let qs: Vec<By> = qs.into_iter().map(Into::into).collect();
        self.run(move |b| b.click_any(qs))
    }

    pub fn fill_any(
        &self,
        qs: impl IntoIterator<Item = impl Into<By>>,
        text: impl Into<String>,
    ) -> LpFuture<String> {
        let qs: Vec<By> = qs.into_iter().map(Into::into).collect();
        let text = text.into();
        self.run(move |b| b.fill_any(qs, &text))
    }

    pub fn fill_phone(&self, phone: impl Into<String>) -> LpFuture<String> {
        let phone = phone.into();
        self.run(move |b| b.fill_phone(&phone))
    }

    pub fn fill_password(&self, password: impl Into<String>) -> LpFuture<String> {
        let password = password.into();
        self.run(move |b| b.fill_password(&password))
    }

    pub fn fill_sms(&self, code: impl Into<String>) -> LpFuture<String> {
        let code = code.into();
        self.run(move |b| b.fill_sms(&code))
    }

    pub fn slide_any(
        &self,
        knobs: impl IntoIterator<Item = impl Into<By>>,
        distances: Vec<f64>,
    ) -> LpFuture<bool> {
        let knobs: Vec<By> = knobs.into_iter().map(Into::into).collect();
        self.run(move |b| b.slide_any(knobs, &distances))
    }

    pub fn detect_captcha(&self) -> LpFuture<Captcha> {
        self.run(|b| b.detect_captcha())
    }

    pub fn view(&self) -> LpFuture<PageView> {
        self.run(|b| b.view())
    }

    pub fn recent_hits(
        &self,
        needles: impl IntoIterator<Item = impl Into<String>>,
        n: usize,
    ) -> LpFuture<Vec<HttpRecord>> {
        let needles: Vec<String> = needles.into_iter().map(Into::into).collect();
        self.run(move |b| {
            let refs: Vec<&str> = needles.iter().map(String::as_str).collect();
            b.recent_hits(&refs, n)
        })
    }

    pub fn hook(&self, url: impl Into<String>) -> AsyncHookBuilder {
        AsyncHookBuilder {
            browser: self.clone(),
            hook: Hook::new(url),
        }
    }

    pub fn add(&self, hook: Hook) -> LpFuture<u32> {
        self.run(move |b| b.add(&hook))
    }

    pub fn add_hook(&self, json: impl Into<String>) -> LpFuture<u32> {
        let json = json.into();
        self.run(move |b| b.add_hook(&json))
    }

    pub fn clear_hooks(&self) -> LpFuture<()> {
        self.run(|b| b.clear_hooks())
    }

    pub fn hooks(&self) -> LpFuture<Vec<HookRule>> {
        self.run(|b| b.hook_list())
    }

    pub fn pending(&self) -> LpFuture<Vec<PendingRequest>> {
        self.run(|b| b.pending())
    }

    pub fn hits(&self) -> LpFuture<Vec<HookHit>> {
        self.run(|b| b.hits())
    }

    pub fn wait_pending(&self, timeout_ms: u32) -> LpFuture<PendingRequest> {
        self.run(move |b| b.wait_pending(timeout_ms))
    }

    pub fn wait_pending_url(
        &self,
        needle: impl Into<String>,
        timeout_ms: u32,
    ) -> LpFuture<PendingRequest> {
        let needle = needle.into();
        self.run(move |b| b.wait_pending_url(&needle, timeout_ms))
    }

    pub fn resume(&self, id: u32) -> AsyncResumeBuilder {
        AsyncResumeBuilder {
            browser: self.clone(),
            id,
            patch: Modify::new(),
        }
    }

    pub fn reply(&self, id: u32) -> AsyncReplyBuilder {
        AsyncReplyBuilder {
            browser: self.clone(),
            id,
            status: 200,
            headers: Default::default(),
            body: None,
        }
    }

    pub fn fail(&self, id: u32) -> LpFuture<()> {
        self.run(move |b| b.fail_request(id))
    }

    pub fn fail_request(&self, id: u32) -> LpFuture<()> {
        self.fail(id)
    }

    pub fn observe_requests(&self, on: bool) -> LpFuture<()> {
        self.run(move |b| b.observe_requests(on))
    }

    pub fn list_requests(&self) -> LpFuture<Vec<HttpRecord>> {
        self.run(|b| b.list_requests())
    }

    pub fn request(&self, id: u32) -> LpFuture<HttpRecord> {
        self.run(move |b| b.get_request(id))
    }

    pub fn clear_requests(&self) -> LpFuture<()> {
        self.run(|b| b.clear_requests())
    }

    pub fn cookies(&self) -> LpFuture<String> {
        self.run(|b| b.cookies())
    }

    pub fn cookie_list(&self) -> LpFuture<Vec<Cookie>> {
        self.run(|b| b.cookie_list())
    }

    pub fn set_cookie(&self, cookie: Cookie) -> LpFuture<()> {
        self.run(move |b| b.set_cookie(cookie))
    }

    pub fn add_cookies(
        &self,
        domain: impl Into<String>,
        cookies: impl CookieInput,
    ) -> LpFuture<()> {
        let domain = domain.into();
        match cookies.to_cookies() {
            Ok(list) => self.run(move |b| b.add_cookies(&domain, list)),
            Err(message) => ready_err(Error {
                kind: ErrorKind::Invalid,
                message,
            }),
        }
    }

    pub fn replace_cookies(
        &self,
        domain: impl Into<String>,
        cookies: impl CookieInput,
    ) -> LpFuture<()> {
        let domain = domain.into();
        match cookies.to_cookies() {
            Ok(list) => self.run(move |b| b.replace_cookies(&domain, list)),
            Err(message) => ready_err(Error {
                kind: ErrorKind::Invalid,
                message,
            }),
        }
    }

    pub fn set_jar(&self, cookies: serde_json::Value) -> LpFuture<()> {
        self.run(move |b| b.set_jar(cookies))
    }

    pub fn load_cookies(&self, path: impl Into<String>) -> LpFuture<()> {
        let path = path.into();
        self.run(move |b| b.load_cookies(path))
    }

    pub fn save_image(&self, selector: impl Into<String>, path: impl Into<String>) -> LpFuture<()> {
        let selector = selector.into();
        let path = path.into();
        self.run(move |b| b.save_image(&selector, path))
    }

    pub fn set_cookies(&self, cookies: Vec<Cookie>) -> LpFuture<()> {
        self.run(move |b| b.set_cookies(&cookies))
    }

    pub fn set_cookies_json(&self, json: impl Into<String>) -> LpFuture<()> {
        let json = json.into();
        self.run(move |b| b.set_cookies_json(&json))
    }

    pub fn clear_cookies(&self) -> LpFuture<()> {
        self.run(|b| b.clear_cookies())
    }

    pub fn storage(&self, kind: StorageKind) -> LpFuture<String> {
        self.run(move |b| b.storage(kind))
    }

    pub fn local_storage(&self) -> LpFuture<serde_json::Value> {
        self.run(|b| b.local_storage())
    }

    pub fn session_storage(&self) -> LpFuture<serde_json::Value> {
        self.run(|b| b.session_storage())
    }

    pub fn set_storage_json(&self, kind: StorageKind, json: impl Into<String>) -> LpFuture<()> {
        let json = json.into();
        self.run(move |b| b.set_storage_json(kind, &json))
    }

    pub fn set_local_storage(&self, json: impl Into<String>) -> LpFuture<()> {
        let json = json.into();
        self.run(move |b| b.set_local_storage(&json))
    }

    pub fn set_session_storage(&self, json: impl Into<String>) -> LpFuture<()> {
        let json = json.into();
        self.run(move |b| b.set_session_storage(&json))
    }

    pub fn set_headers(&self, headers: Vec<(String, String)>) -> LpFuture<()> {
        self.run(move |b| b.set_headers(headers))
    }

    pub fn clear_storage(&self, kind: Option<StorageKind>) -> LpFuture<()> {
        self.run(move |b| b.clear_storage(kind))
    }

    pub fn new_session(&self) -> LpFuture<()> {
        self.run(|b| b.new_session())
    }

    pub fn new_page(&self) -> LpFuture<()> {
        self.run(|b| b.new_page())
    }

    pub fn page_count(&self) -> LpFuture<u32> {
        self.run(|b| Ok(b.page_count()))
    }

    pub fn set_page(&self, index: u32) -> LpFuture<()> {
        self.run(move |b| b.set_page(index))
    }

    pub fn close_page(&self) -> LpFuture<()> {
        self.run(|b| b.close_page())
    }

    pub fn pages(&self) -> LpFuture<Vec<PageInfo>> {
        self.run(|b| b.page_list())
    }

    pub fn frames(&self) -> LpFuture<Vec<FrameInfo>> {
        self.run(|b| b.frame_list())
    }

    pub fn set_frame(&self, frame_id: u32) -> LpFuture<()> {
        self.run(move |b| b.set_frame(frame_id))
    }

    pub fn frame_selector(&self, selector: impl Into<String>) -> LpFuture<()> {
        let selector = selector.into();
        self.run(move |b| b.frame_selector(&selector))
    }

    pub fn images(&self) -> LpFuture<Vec<ImageInfo>> {
        self.run(|b| b.image_list())
    }

    pub fn medias(&self) -> LpFuture<Vec<MediaInfo>> {
        self.run(|b| b.media_list())
    }

    pub fn image_bytes(&self, selector: impl Into<String>) -> LpFuture<Vec<u8>> {
        let selector = selector.into();
        self.run(move |b| b.image_bytes(&selector))
    }

    pub fn media_bytes(&self, selector: impl Into<String>) -> LpFuture<Vec<u8>> {
        let selector = selector.into();
        self.run(move |b| b.media_bytes(&selector))
    }

    pub fn media_file(&self, selector: impl Into<String>) -> LpFuture<Vec<u8>> {
        let selector = selector.into();
        self.run(move |b| b.media_file(&selector))
    }

    pub fn trace_enable(&self) -> LpFuture<()> {
        self.run(|b| b.trace().enable())
    }

    pub fn trace_disable(&self) -> LpFuture<()> {
        self.run(|b| b.trace().disable())
    }

    pub fn trace_clear(&self) -> LpFuture<()> {
        self.run(|b| b.trace().clear())
    }

    pub fn trace_dump(&self) -> LpFuture<String> {
        self.run(|b| b.trace().dump())
    }

    pub fn dump_to_dir(&self, dir: impl Into<String>) -> LpFuture<()> {
        let dir = dir.into();
        self.run(move |b| b.trace().dump_to_dir(dir))
    }

    pub fn get(&self, url: impl Into<String>) -> LpFuture<HttpResponse> {
        let url = url.into();
        self.run(move |b| b.get(&url))
    }

    pub fn post(&self, url: impl Into<String>) -> AsyncRequest {
        self.req("POST", url)
    }

    pub fn put(&self, url: impl Into<String>) -> AsyncRequest {
        self.req("PUT", url)
    }

    pub fn delete(&self, url: impl Into<String>) -> AsyncRequest {
        self.req("DELETE", url)
    }

    pub fn head(&self, url: impl Into<String>) -> AsyncRequest {
        self.req("HEAD", url)
    }

    pub fn page_result(&self) -> LpFuture<crate::PageResult> {
        self.run(|b| b.page_result())
    }

    pub fn open_result(&self, url: impl Into<String>) -> LpFuture<crate::PageResult> {
        let url = url.into();
        self.run(move |b| b.open_result(&url))
    }

    pub fn last_nav(&self) -> LpFuture<Nav> {
        self.run(|b| b.last_nav())
    }

    pub fn req(&self, method: impl Into<String>, url: impl Into<String>) -> AsyncRequest {
        AsyncRequest {
            page: self.clone(),
            spec: HttpSpec::new(method, url),
            err: None,
            inflight: None,
        }
    }

    pub(crate) fn send_spec(&self, spec: HttpSpec) -> LpFuture<HttpResponse> {
        self.run(move |b| spec.send(b))
    }

    /// Open a tab, run `body` on the engine thread, then close that tab.
    pub fn tab<T, F>(&self, body: F) -> LpFuture<T>
    where
        T: Send + 'static,
        F: FnOnce(&mut Browser) -> Result<T> + Send + 'static,
    {
        self.run(move |b| b.tab(body))
    }

    /// Close every tab, then stop the engine thread and wait until it is gone.
    pub fn quit(self) -> LpFuture<()> {
        let handle = self.clone();
        let fut = submit(&handle, |b| b.close_tabs());
        fut.finish_with(move || drop(handle))
    }

    pub fn ele(&self, q: impl Into<String>) -> LpFuture<Elem> {
        let q = q.into();
        self.run(move |b| b.ele(q.as_str()))
    }

    pub fn ele_by(&self, q: By) -> LpFuture<Elem> {
        self.run(move |b| b.ele(q))
    }

    pub fn ele_rel(&self, from: impl Into<String>, kind: Rel, q: Option<By>) -> LpFuture<Elem> {
        let from = from.into();
        self.run(move |b| b.ele_rel(&from, kind, q))
    }

    pub fn wait_visible(&self, q: impl Into<String>, timeout_ms: u32) -> LpFuture<()> {
        let q = q.into();
        self.run(move |b| b.wait_visible(q.as_str(), timeout_ms))
    }

    pub fn wait_clickable(&self, q: impl Into<String>, timeout_ms: u32) -> LpFuture<()> {
        let q = q.into();
        self.run(move |b| b.wait_clickable(q.as_str(), timeout_ms))
    }

    pub fn wait_hidden(&self, q: impl Into<String>, timeout_ms: u32) -> LpFuture<()> {
        let q = q.into();
        self.run(move |b| b.wait_hidden(q.as_str(), timeout_ms))
    }

    pub fn wait_gone(&self, q: impl Into<String>, timeout_ms: u32) -> LpFuture<()> {
        let q = q.into();
        self.run(move |b| b.wait_gone(q.as_str(), timeout_ms))
    }

    pub fn wait_stable(&self, q: impl Into<String>, timeout_ms: u32) -> LpFuture<()> {
        let q = q.into();
        self.run(move |b| b.wait_stable(q.as_str(), timeout_ms))
    }

    pub fn wait_files(&self, q: impl Into<String>, timeout_ms: u32) -> LpFuture<()> {
        let q = q.into();
        self.run(move |b| b.wait_files(q.as_str(), timeout_ms))
    }

    pub fn wait_title(&self, needle: impl Into<String>, timeout_ms: u32) -> LpFuture<()> {
        let needle = needle.into();
        self.run(move |b| b.wait_title(&needle, timeout_ms))
    }

    pub fn wait_url(&self, needle: impl Into<String>, timeout_ms: u32) -> LpFuture<()> {
        let needle = needle.into();
        self.run(move |b| b.wait_url(&needle, timeout_ms))
    }

    pub fn wait_tab(&self, count: u32, timeout_ms: u32) -> LpFuture<()> {
        self.run(move |b| b.wait_tab(count, timeout_ms))
    }

    pub fn set_download_dir(&self, dir: impl Into<PathBuf>, rename: Rename) -> LpFuture<()> {
        let dir = dir.into();
        self.run(move |b| b.set_download_dir(dir, rename))
    }

    pub fn downloads(&self) -> LpFuture<Vec<DownloadTask>> {
        self.run(|b| b.downloads())
    }

    pub fn wait_download(&self, timeout_ms: u32) -> LpFuture<DownloadTask> {
        self.run(move |b| b.wait_download(timeout_ms))
    }

    pub fn click_download(
        &self,
        q: impl Into<String>,
        dest: impl Into<PathBuf>,
    ) -> LpFuture<PathBuf> {
        let q = q.into();
        let dest = dest.into();
        self.run(move |b| b.click_download(q.as_str(), dest))
    }

    pub fn save_url(
        &self,
        url: impl Into<String>,
        path: impl Into<PathBuf>,
        retries: u32,
    ) -> LpFuture<PathBuf> {
        let url = url.into();
        let path = path.into();
        self.run(move |b| b.save_url(&url, path, retries))
    }

    pub fn streams(&self) -> LpFuture<Vec<StreamEvent>> {
        self.run(|b| b.streams())
    }

    pub fn clear_streams(&self) -> LpFuture<()> {
        self.run(|b| b.clear_streams())
    }

    pub fn wait_ws(&self, needle: impl Into<String>, timeout_ms: u32) -> LpFuture<StreamEvent> {
        let needle = needle.into();
        self.run(move |b| b.wait_ws(&needle, timeout_ms))
    }

    pub fn wait_sse(&self, needle: impl Into<String>, timeout_ms: u32) -> LpFuture<StreamEvent> {
        let needle = needle.into();
        self.run(move |b| b.wait_sse(&needle, timeout_ms))
    }

    pub fn set_proxy_auth(
        &self,
        proxy: impl Into<String>,
        user: impl Into<String>,
        pass: impl Into<String>,
    ) -> LpFuture<()> {
        let proxy = proxy.into();
        let user = user.into();
        let pass = pass.into();
        self.run(move |b| b.set_proxy_auth(&proxy, &user, &pass))
    }

    /// Isolated engine thread: same fingerprint / UA / proxy / headers, empty jar.
    pub fn context(&self) -> Result<Self> {
        let snap = self.session_json().block()?;
        builder_from_session_json(&snap).spawn()
    }

    pub fn patch(&self, p: impl Into<Patch>) -> LpFuture<()> {
        let p = p.into();
        self.run(move |b| b.patch(p))
    }
}

/// Protocol request on a worker thread. `.await` sends it. `.send().block()` waits.
pub struct AsyncRequest {
    page: AsyncBrowser,
    spec: HttpSpec,
    err: Option<Error>,
    inflight: Option<LpFuture<HttpResponse>>,
}

impl AsyncRequest {
    pub fn header(mut self, name: impl Into<String>, value: impl Into<String>) -> Self {
        self.spec.headers.insert(name.into(), value.into());
        self
    }

    pub fn query(mut self, name: impl Into<String>, value: impl Into<String>) -> Self {
        self.spec.query.insert(name.into(), value.into());
        self
    }

    pub fn queries<I, K, V>(mut self, pairs: I) -> Self
    where
        I: IntoIterator<Item = (K, V)>,
        K: Into<String>,
        V: Into<String>,
    {
        for (k, v) in pairs {
            self.spec.query.insert(k.into(), v.into());
        }
        self
    }

    pub fn timeout_ms(mut self, ms: u32) -> Self {
        self.spec.timeout_ms = ms;
        self
    }

    pub fn bearer(self, token: impl AsRef<str>) -> Self {
        let token = token.as_ref().to_string();
        self.header("Authorization", format!("Bearer {token}"))
    }

    pub fn body(mut self, text: impl Into<String>) -> Self {
        self.spec.body = Some(text.into());
        self.spec.body_b64 = None;
        self
    }

    /// Raw bytes, including ciphertext. Always base64 on the wire.
    pub fn bytes(mut self, bytes: impl AsRef<[u8]>) -> Self {
        self.spec.body = None;
        self.spec.body_b64 = Some(crate::http::b64_std(bytes.as_ref()));
        self
    }

    pub fn body_bytes(self, bytes: impl AsRef<[u8]>) -> Self {
        self.bytes(bytes)
    }

    pub fn file(mut self, path: impl AsRef<std::path::Path>) -> Self {
        match std::fs::read(path) {
            Ok(bytes) => self
                .header("Content-Type", "application/octet-stream")
                .bytes(bytes),
            Err(err) => {
                self.err = Some(Error {
                    kind: ErrorKind::Invalid,
                    message: err.to_string(),
                });
                self
            }
        }
    }

    pub fn upload(mut self, field: impl Into<String>, path: impl AsRef<std::path::Path>) -> Self {
        let path = path.as_ref();
        let filename = path.file_name().and_then(|s| s.to_str()).unwrap_or("file");
        match std::fs::read(path) {
            Ok(bytes) => self.multipart(Multipart::new().file(field, filename, bytes)),
            Err(err) => {
                self.err = Some(Error {
                    kind: ErrorKind::Invalid,
                    message: err.to_string(),
                });
                self
            }
        }
    }

    pub fn json(self, body: &serde_json::Value) -> Self {
        self.header("Content-Type", "application/json")
            .body(body.to_string())
    }

    pub fn form<I, K, V>(self, fields: I) -> Self
    where
        I: IntoIterator<Item = (K, V)>,
        K: AsRef<str>,
        V: AsRef<str>,
    {
        let body = crate::http::form_encode(fields);
        self.header("Content-Type", "application/x-www-form-urlencoded")
            .body(body)
    }

    pub fn multipart(self, form: Multipart) -> Self {
        let (body, ctype) = form.into_parts();
        self.header("Content-Type", ctype).body_bytes(body)
    }

    pub fn spec(self) -> HttpSpec {
        self.spec
    }

    pub fn send(self) -> LpFuture<HttpResponse> {
        if let Some(err) = self.err {
            return ready_err(err);
        }
        self.page.send_spec(self.spec)
    }

    pub fn block(self) -> Result<HttpResponse> {
        self.send().block()
    }
}

impl Future for AsyncRequest {
    type Output = Result<HttpResponse>;

    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Self::Output> {
        let this = self.get_mut();
        if this.inflight.is_none() {
            if let Some(err) = this.err.take() {
                return Poll::Ready(Err(err));
            }
            let spec = std::mem::take(&mut this.spec);
            let page = this.page.clone();
            this.inflight = Some(page.send_spec(spec));
        }
        Pin::new(this.inflight.as_mut().unwrap()).poll(cx)
    }
}

/// Playwright-style handle. `fill` / `click` wait until the node is usable.
#[derive(Clone)]
pub struct Locator {
    page: AsyncBrowser,
    by: By,
}

impl Locator {
    pub fn fill(&self, text: impl Into<String>) -> LpFuture<()> {
        let by = self.by.clone();
        let text = text.into();
        self.page.run(move |b| {
            b.wait_visible(by.clone(), 0)?;
            let sel = b.resolve(by)?;
            b.fill(&sel, &text)
        })
    }

    pub fn click(&self) -> LpFuture<()> {
        let by = self.by.clone();
        self.page.run(move |b| {
            b.wait_clickable(by.clone(), 0)?;
            let sel = b.resolve(by)?;
            b.click(&sel)
        })
    }

    pub fn wait(&self, timeout_ms: u32) -> LpFuture<()> {
        let by = self.by.clone();
        self.page.run(move |b| b.wait_visible(by, timeout_ms))
    }

    pub fn screenshot(&self) -> LpFuture<Vec<u8>> {
        let by = self.by.clone();
        self.page.run(move |b| {
            let sel = b.resolve(by)?;
            b.screenshot(&sel)
        })
    }

    pub fn image_bytes(&self) -> LpFuture<Vec<u8>> {
        let by = self.by.clone();
        self.page.run(move |b| {
            let sel = b.resolve(by)?;
            b.image_bytes(&sel)
        })
    }
}

pub struct AsyncHookBuilder {
    browser: AsyncBrowser,
    hook: Hook,
}

impl AsyncHookBuilder {
    pub fn glob(mut self) -> Self {
        self.hook = self.hook.glob();
        self
    }
    pub fn regex(mut self) -> Self {
        self.hook = self.hook.regex();
        self
    }
    pub fn exact(mut self) -> Self {
        self.hook = self.hook.exact();
        self
    }
    pub fn flags(mut self, flags: impl Into<String>) -> Self {
        self.hook = self.hook.flags(flags);
        self
    }
    pub fn ignore_case(mut self) -> Self {
        self.hook = self.hook.ignore_case();
        self
    }
    pub fn resource(mut self, resource: impl Into<String>) -> Self {
        self.hook = self.hook.resource(resource);
        self
    }
    pub fn resources(mut self, items: &[crate::Resource]) -> Self {
        self.hook = self.hook.resources(items);
        self
    }
    pub fn xhr(mut self) -> Self {
        self.hook = self.hook.xhr();
        self
    }
    pub fn fetch(mut self) -> Self {
        self.hook = self.hook.fetch();
        self
    }
    pub fn document(mut self) -> Self {
        self.hook = self.hook.document();
        self
    }
    pub fn all(mut self) -> Self {
        self.hook = self.hook.all();
        self
    }
    pub fn method(mut self, method: impl Into<String>) -> Self {
        self.hook = self.hook.method(method);
        self
    }
    pub fn listen(mut self) -> Self {
        self.hook = self.hook.action_listen();
        self
    }
    pub fn pause(mut self) -> Self {
        self.hook = self.hook.action_pause();
        self
    }
    pub fn abort(mut self) -> Self {
        self.hook = self.hook.action_abort();
        self
    }
    pub fn modify(mut self) -> Self {
        self.hook = self.hook.modify();
        self
    }
    pub fn fulfill(mut self, status: u16, body: impl Into<String>) -> Self {
        self.hook = self.hook.fulfill(status, body);
        self
    }
    pub fn set_url(mut self, url: impl Into<String>) -> Self {
        self.hook = self.hook.set_url(url);
        self
    }
    pub fn set_method(mut self, method: impl Into<String>) -> Self {
        self.hook = self.hook.set_method(method);
        self
    }
    pub fn set_header(mut self, name: impl Into<String>, value: impl Into<String>) -> Self {
        self.hook = self.hook.set_header(name, value);
        self
    }
    pub fn add_header(mut self, name: impl Into<String>, value: impl Into<String>) -> Self {
        self.hook = self.hook.add_header(name, value);
        self
    }
    pub fn set_body(mut self, body: impl Into<String>) -> Self {
        self.hook = self.hook.set_body(body);
        self
    }
    pub fn header(mut self, name: impl Into<String>, value: impl Into<String>) -> Self {
        self.hook = self.hook.header(name, value);
        self
    }
    pub fn body(mut self, body: impl Into<String>) -> Self {
        self.hook = self.hook.body(body);
        self
    }
    pub fn status(mut self, status: u16) -> Self {
        self.hook = self.hook.status(status);
        self
    }
    pub fn add(self) -> LpFuture<u32> {
        self.browser.add(self.hook)
    }
}

pub struct AsyncResumeBuilder {
    browser: AsyncBrowser,
    id: u32,
    patch: Modify,
}

impl AsyncResumeBuilder {
    pub fn url(mut self, url: impl Into<String>) -> Self {
        self.patch = self.patch.url(url);
        self
    }
    pub fn method(mut self, method: impl Into<String>) -> Self {
        self.patch = self.patch.method(method);
        self
    }
    pub fn header(mut self, name: impl Into<String>, value: impl Into<String>) -> Self {
        self.patch = self.patch.header(name, value);
        self
    }
    pub fn add_header(mut self, name: impl Into<String>, value: impl Into<String>) -> Self {
        self.patch = self.patch.add_header(name, value);
        self
    }
    pub fn body(mut self, body: impl Into<String>) -> Self {
        self.patch = self.patch.body(body);
        self
    }
    pub fn send(self) -> LpFuture<()> {
        self.browser.run(move |b| {
            if self.patch.is_empty() {
                b.continue_request(self.id, None)
            } else {
                let json = self.patch.to_json();
                b.continue_request(self.id, Some(&json))
            }
        })
    }
}

pub struct AsyncReplyBuilder {
    browser: AsyncBrowser,
    id: u32,
    status: u16,
    headers: std::collections::BTreeMap<String, String>,
    body: Option<String>,
}

impl AsyncReplyBuilder {
    pub fn status(mut self, status: u16) -> Self {
        self.status = status;
        self
    }
    pub fn header(mut self, name: impl Into<String>, value: impl Into<String>) -> Self {
        self.headers.insert(name.into(), value.into());
        self
    }
    pub fn body(mut self, body: impl Into<String>) -> Self {
        self.body = Some(body.into());
        self
    }
    pub fn send(self) -> LpFuture<()> {
        self.browser.run(move |b| {
            let mut reply = b.reply(self.id).status(self.status);
            for (name, value) in self.headers {
                reply = reply.header(name, value);
            }
            if let Some(body) = self.body {
                reply = reply.body(body);
            }
            reply.send()
        })
    }
}

struct Inner<T> {
    value: Mutex<Option<Result<T>>>,
    waker: Mutex<Option<Waker>>,
    cv: Condvar,
    done: AtomicBool,
}

impl<T> Inner<T> {
    fn new() -> Self {
        Self {
            value: Mutex::new(None),
            waker: Mutex::new(None),
            cv: Condvar::new(),
            done: AtomicBool::new(false),
        }
    }
}

fn complete<T>(inner: &Arc<Inner<T>>, result: Result<T>) {
    *inner.value.lock().unwrap_or_else(|e| e.into_inner()) = Some(result);
    inner.done.store(true, Ordering::Release);
    inner.cv.notify_all();
    if let Some(waker) = inner.waker.lock().unwrap_or_else(|e| e.into_inner()).take() {
        waker.wake();
    }
}

fn submit<T, F>(browser: &AsyncBrowser, f: F) -> LpFuture<T>
where
    T: Send + 'static,
    F: FnOnce(&mut Browser) -> Result<T> + Send + 'static,
{
    let inner = Arc::new(Inner::new());
    let done = inner.clone();
    let job = Job::Work(Box::new(move |b| complete(&done, f(b))));
    match browser.inner.tx.lock() {
        Ok(guard) => {
            if let Some(tx) = guard.as_ref() {
                if tx.send(job).is_err() {
                    complete(&inner, dead());
                }
            } else {
                complete(&inner, dead());
            }
        }
        Err(_) => complete(&inner, dead()),
    }
    LpFuture {
        inner,
        finish: None,
    }
}

fn dead<T>() -> Result<T> {
    Err(Error {
        kind: ErrorKind::Internal,
        message: "browser thread stopped".into(),
    })
}

fn ready_err<T: Send + 'static>(err: Error) -> LpFuture<T> {
    let inner = Arc::new(Inner::new());
    complete(&inner, Err(err));
    LpFuture {
        inner,
        finish: None,
    }
}

/// Runtime-agnostic future: `.await` on tokio, or `.block()` from sync code.
/// The engine runs on its own thread, so waiting here does not need the tokio
/// reactor. Inside a multi-thread tokio runtime, `.block()` uses
/// `block_in_place` (feature `tokio`) so other tasks keep running.
pub struct LpFuture<T> {
    inner: Arc<Inner<T>>,
    finish: Option<Box<dyn FnOnce() + Send>>,
}

impl<T> LpFuture<T> {
    fn finish_with(mut self, f: impl FnOnce() + Send + 'static) -> Self {
        self.finish = Some(Box::new(f));
        self
    }

    fn take_finish(&mut self) {
        if let Some(f) = self.finish.take() {
            f();
        }
    }

    pub fn block(mut self) -> Result<T> {
        let result = wait_on(&self);
        self.take_finish();
        result
    }
}

impl<T> Drop for LpFuture<T> {
    fn drop(&mut self) {
        self.take_finish();
    }
}

impl<T> Future for LpFuture<T> {
    type Output = Result<T>;

    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Self::Output> {
        let this = self.get_mut();
        let ready = this
            .inner
            .value
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .take();
        if let Some(v) = ready {
            this.take_finish();
            return Poll::Ready(v);
        }
        *this.inner.waker.lock().unwrap_or_else(|e| e.into_inner()) = Some(cx.waker().clone());
        let ready = this
            .inner
            .value
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .take();
        if let Some(v) = ready {
            this.take_finish();
            Poll::Ready(v)
        } else {
            Poll::Pending
        }
    }
}

fn wait_on<T>(fut: &LpFuture<T>) -> Result<T> {
    #[cfg(feature = "tokio")]
    if let Ok(handle) = tokio::runtime::Handle::try_current() {
        if handle.runtime_flavor() == tokio::runtime::RuntimeFlavor::MultiThread {
            return tokio::task::block_in_place(|| wait_cond(fut));
        }
    }
    wait_cond(fut)
}

fn wait_cond<T>(fut: &LpFuture<T>) -> Result<T> {
    let mut guard = fut.inner.value.lock().unwrap_or_else(|e| e.into_inner());
    while guard.is_none() {
        guard = fut.inner.cv.wait(guard).unwrap_or_else(|e| e.into_inner());
    }
    guard.take().unwrap_or_else(dead)
}

pub(crate) fn spawn_builder(builder: BrowserBuilder) -> Result<AsyncBrowser> {
    let (tx, rx) = mpsc::channel::<Job>();
    let (ready_tx, ready_rx) = mpsc::channel::<(std::thread::ThreadId, Result<()>)>();
    let join = thread::Builder::new()
        .name("wisp".into())
        .spawn(move || {
            let id = thread::current().id();
            match builder.launch() {
                Ok(mut browser) => {
                    let _ = ready_tx.send((id, Ok(())));
                    while let Ok(job) = rx.recv() {
                        match job {
                            Job::Work(f) => f(&mut browser),
                            Job::Stop => break,
                        }
                    }
                }
                Err(err) => {
                    let _ = ready_tx.send((id, Err(err)));
                }
            }
        })
        .map_err(|err| Error {
            kind: ErrorKind::Internal,
            message: format!("spawn browser thread: {err}"),
        })?;
    let (worker, ready) = ready_rx.recv().map_err(|_| Error {
        kind: ErrorKind::Internal,
        message: "browser thread exited before ready".into(),
    })?;
    if let Err(err) = ready {
        let _ = join.join();
        return Err(err);
    }
    Ok(AsyncBrowser {
        inner: Arc::new(Shared {
            tx: Mutex::new(Some(tx)),
            join: Mutex::new(Some(join)),
            worker,
        }),
    })
}

/// Drive an `async fn` without tokio. `LpFuture` also has `.block()`.
pub fn block_on<T>(fut: impl Future<Output = T>) -> T {
    struct Unpark(thread::Thread);

    impl Unpark {
        fn waker(self: &Arc<Self>) -> Waker {
            let ptr = Arc::into_raw(self.clone()) as *const ();
            unsafe { Waker::from_raw(RawWaker::new(ptr, &UNPARK_VTABLE)) }
        }
    }

    const UNPARK_VTABLE: RawWakerVTable = RawWakerVTable::new(
        |p| {
            unsafe { Arc::increment_strong_count(p as *const Unpark) };
            RawWaker::new(p, &UNPARK_VTABLE)
        },
        |p| {
            unsafe { Arc::from_raw(p as *const Unpark) }.0.unpark();
        },
        |p| {
            let arc = unsafe { Arc::from_raw(p as *const Unpark) };
            arc.0.unpark();
            std::mem::forget(arc);
        },
        |p| {
            drop(unsafe { Arc::from_raw(p as *const Unpark) });
        },
    );

    let unpark = Arc::new(Unpark(thread::current()));
    let waker = unpark.waker();
    let mut cx = Context::from_waker(&waker);
    let mut fut = std::pin::pin!(fut);
    loop {
        match fut.as_mut().poll(&mut cx) {
            Poll::Ready(v) => return v,
            Poll::Pending => thread::park(),
        }
    }
}

/// Wait for two already-queued futures. If they belong to different
/// `AsyncBrowser`s they overlap; on one handle they still run in order.
pub fn join<A: Send, B: Send>(a: LpFuture<A>, b: LpFuture<B>) -> Result<(A, B)> {
    Ok((a.block()?, b.block()?))
}

pub fn join_all<T: Send>(futs: impl IntoIterator<Item = LpFuture<T>>) -> Result<Vec<T>> {
    futs.into_iter().map(|f| f.block()).collect()
}
