//! HTTP session that shares the engine cookie jar / proxy / extra headers
//! with `Browser`. No navigation, no page JS.

use crate::cookie::{Cookie, CookieInput};
use crate::http::{HttpSpec, RequestBuilder};
use crate::{Browser, BrowserBuilder, Http, HttpResponse, Patch, Result};

/// Owns an engine runtime but never navigates unless you call `open` /
/// `into_browser`.
pub struct Session {
    browser: Browser,
}

impl Session {
    pub fn new() -> Result<Self> {
        Self::protocol()
    }

    /// Browser fingerprint + TLS, no SPA. Same as [`Browser::protocol`].
    pub fn protocol() -> Result<Self> {
        Ok(Self {
            browser: Browser::defaults().protocol().launch()?,
        })
    }

    pub fn launch() -> Result<Self> {
        Self::new()
    }

    /// Process-wide protocol isolate. Reuse this for concurrent HTTP.
    pub fn shared() -> Result<crate::Slot> {
        crate::Hub::get().protocol("default")
    }

    pub fn from_browser(browser: Browser) -> Self {
        Self { browser }
    }

    pub fn browser(&mut self) -> &mut Browser {
        &mut self.browser
    }

    pub fn into_browser(self) -> Browser {
        self.browser
    }

    /// Same cookies, then navigate.
    pub fn open(self, url: &str) -> Result<Browser> {
        let mut page = self.browser;
        page.open(url)?;
        Ok(page)
    }

    pub fn http(&mut self) -> Http<'_> {
        self.browser.http()
    }

    pub fn get(&mut self, url: &str) -> Result<HttpResponse> {
        self.browser.http().get(url)
    }

    pub fn post(&mut self, url: &str, body: impl AsRef<[u8]>) -> Result<HttpResponse> {
        self.browser.http().post(url, body)
    }

    pub fn post_json(&mut self, url: &str, body: &serde_json::Value) -> Result<HttpResponse> {
        self.browser.http().post_json(url, body)
    }

    pub fn put(&mut self, url: &str) -> RequestBuilder<'_> {
        self.browser.req("PUT", url)
    }

    pub fn patch(&mut self, url: &str) -> RequestBuilder<'_> {
        self.browser.req("PATCH", url)
    }

    pub fn delete(&mut self, url: &str) -> RequestBuilder<'_> {
        self.browser.req("DELETE", url)
    }

    pub fn req(&mut self, method: impl Into<String>, url: impl Into<String>) -> RequestBuilder<'_> {
        self.browser.req(method, url)
    }

    pub fn send(&mut self, spec: &HttpSpec) -> Result<HttpResponse> {
        spec.send(&mut self.browser)
    }

    pub fn send_json(&mut self, v: &serde_json::Value) -> Result<HttpResponse> {
        HttpSpec::from_value(v)?.send(&mut self.browser)
    }

    pub fn request(
        &mut self,
        method: &str,
        url: &str,
        body: Option<&str>,
        headers: &[(&str, &str)],
    ) -> Result<HttpResponse> {
        self.browser.http_req(method, url, body, headers)
    }

    pub fn add_cookies(&mut self, domain: &str, cookies: impl CookieInput) -> Result<()> {
        self.browser.add_cookies(domain, cookies)
    }

    pub fn replace_cookies(&mut self, domain: &str, cookies: impl CookieInput) -> Result<()> {
        self.browser.replace_cookies(domain, cookies)
    }

    /// Clear this session's cookies and storage. The document stays.
    pub fn reset_identity(&mut self) -> Result<()> {
        self.browser.reset_identity()
    }

    pub fn cookies(&mut self) -> Result<String> {
        self.browser.cookies()
    }

    pub fn cookie_list(&mut self) -> Result<Vec<Cookie>> {
        self.browser.cookie_list()
    }

    pub fn set_proxy(&mut self, proxy: Option<&str>) -> Result<()> {
        self.browser.set_proxy(proxy)
    }

    pub fn set_proxy_auth(&mut self, proxy: &str, user: &str, pass: &str) -> Result<()> {
        self.browser.set_proxy_auth(proxy, user, pass)
    }

    pub fn set_extra_header(&mut self, name: &str, value: &str) -> Result<()> {
        self.browser.set_extra_header(name, value)
    }

    pub fn set_user_agent(&mut self, ua: &str) -> Result<()> {
        self.browser.set_user_agent(ua)
    }

    /// Location / document for this session (not HTTP PATCH — that is `req("PATCH", url)`).
    pub fn set_env(&mut self, p: impl Into<Patch>) -> Result<()> {
        self.browser.patch(p)
    }

    /// Run a fetched HTML body at its origin. Does not `goto` the live site.
    pub fn play(&mut self, res: &HttpResponse) -> Result<crate::Play> {
        self.browser.play(res)
    }

    pub fn play_html(&mut self, url: &str, html: &str) -> Result<crate::Play> {
        self.browser.play_html(url, html)
    }

    pub fn play_html_with(
        &mut self,
        url: &str,
        html: &str,
        opts: crate::PlayOpts,
    ) -> Result<crate::Play> {
        self.browser.play_html_with(url, html, opts)
    }

    pub fn play_until(
        &mut self,
        res: &HttpResponse,
        until: crate::PlayUntil,
    ) -> Result<crate::Play> {
        self.browser.play_until(res, until)
    }

    pub fn is_blank(&mut self) -> bool {
        self.browser.is_blank()
    }

    pub fn origin_ready(&mut self, site: &str) -> bool {
        self.browser.origin_ready(site)
    }

    pub fn ensure_origin(&mut self, site: &str) -> Result<bool> {
        self.browser.ensure_origin(site)
    }

    /// Stub (or `html`) at `site`. Does not fetch the live page.
    pub fn ensure_origin_html(&mut self, site: &str, html: &str) -> Result<bool> {
        self.browser.ensure_origin_html(site, html)
    }

    pub fn document_cookie(&mut self, name: &str) -> Result<Option<String>> {
        self.browser.document_cookie(name)
    }

    pub fn drop_page(&mut self) -> Result<()> {
        self.browser.drop_page()
    }

    pub fn gc(&mut self) -> Result<()> {
        self.browser.gc()
    }
}

impl BrowserBuilder {
    /// Launch a cookie/proxy HTTP session (no page until `open` / `into_browser`).
    pub fn session(self) -> Result<Session> {
        Ok(Session::from_browser(self.launch()?))
    }
}
