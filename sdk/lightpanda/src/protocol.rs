//! Protocol mode: browser fingerprint / TLS / cookie jar, no page session.
//!
//! HTTP is the hot path. [`Browser::play_until`] runs an **already fetched**
//! HTML body only long enough for a named cookie or a global function, with
//! images, stylesheets, iframes and workers left off, then drops the document.
//! The cookie jar stays, and `eval` still runs on the empty page.
//! [`Browser::play`] keeps the document for a later `eval` on that origin.
//! Neither call follows the next document navigation. [`Browser::ensure_origin_html`]
//! is the same ready-check as [`Browser::ensure_origin`], but plays a stub
//! (or given body) instead of fetching the live page. The crate does not know
//! any site wall.

use crate::{Browser, GotoOptions, HttpResponse, Result, WaitUntil};

/// Default isolate cap when the process has not set one. Engine min is 64.
pub const DEFAULT_HEAP_MB: &str = "64";

/// Body used when [`ensure_origin_html`] is given an empty `html`.
pub const ORIGIN_STUB: &str = "<!doctype html><html><head></head><body></body></html>";

/// Options for [`Browser::play`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PlayOpts {
    /// Pump after the document is set. `0` = 2.5s.
    pub wait_ms: u32,
    /// Hooked document navigation timeout. `0` = 4s.
    pub nav_ms: u32,
}

impl Default for PlayOpts {
    fn default() -> Self {
        Self {
            wait_ms: 0,
            nav_ms: 0,
        }
    }
}

impl PlayOpts {
    pub const fn ms(wait_ms: u32) -> Self {
        Self { wait_ms, nav_ms: 0 }
    }

    pub const fn nav(wait_ms: u32, nav_ms: u32) -> Self {
        Self { wait_ms, nav_ms }
    }
}

/// Result of [`Browser::play`] or [`Browser::play_until`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Play {
    pub url: String,
    pub status: u16,
    pub cookies_changed: bool,
    /// [`PlayUntil`] dropped the document after the signal. The jar stays.
    pub released: bool,
    /// String returned by [`PlayUntil::call`], taken before the document was released.
    pub value: Option<String>,
}

/// Stop condition for [`Browser::play_until`].
///
/// This is the protocol environment run. It does not use the automation
/// document: stylesheets, images, iframes and workers stay off, and the wait
/// is a cookie name or a global function, not the first cookie and not a click.
/// `release` (the default) then discards the document.
#[derive(Clone, Debug)]
pub struct PlayUntil {
    cookie: Option<String>,
    function: Option<String>,
    call: bool,
    wait_ms: u32,
    nav_ms: u32,
    release: bool,
}

impl PlayUntil {
    /// Wait until a cookie with this exact name is in the jar.
    pub fn cookie(name: impl Into<String>) -> Self {
        Self::base(Some(name.into()), None)
    }

    /// Wait until `window.<name>` is a function. `name` may be dotted (`TDC.getData`).
    pub fn function(name: impl Into<String>) -> Self {
        Self::base(None, Some(name.into()))
    }

    /// Also wait for this function. Either signal is enough.
    #[must_use]
    pub fn and_function(mut self, name: impl Into<String>) -> Self {
        self.function = Some(name.into());
        self
    }

    /// Also wait for this cookie. Either signal is enough.
    #[must_use]
    pub fn and_cookie(mut self, name: impl Into<String>) -> Self {
        self.cookie = Some(name.into());
        self
    }

    /// Call the function once it appears and store the string result on [`Play::value`].
    #[must_use]
    pub fn call(mut self) -> Self {
        self.call = true;
        self
    }

    #[must_use]
    pub fn wait_ms(mut self, ms: u32) -> Self {
        self.wait_ms = ms;
        self
    }

    /// Leave the document up. The default drops it after the signal.
    #[must_use]
    pub fn keep_page(mut self) -> Self {
        self.release = false;
        self
    }

    fn base(cookie: Option<String>, function: Option<String>) -> Self {
        Self {
            cookie,
            function,
            call: false,
            wait_ms: 15_000,
            nav_ms: 4_000,
            release: true,
        }
    }
}

/// Cap heap / HTTP cache before the first isolate is created.
/// Existing process env wins.
pub fn apply_env() {
    set_if_empty("LIGHTPANDA_V8_MAX_HEAP_MB", DEFAULT_HEAP_MB);
    set_if_empty("WISP_V8_MAX_HEAP_MB", DEFAULT_HEAP_MB);
    set_if_empty("LIGHTPANDA_HTTP_CACHE_ENTRIES", "16");
    set_if_empty("LIGHTPANDA_HTTP_MAX_CONCURRENT", "16");
    set_if_empty("LIGHTPANDA_LOAD_RESOURCES", "none");
}

fn set_if_empty(key: &str, value: &str) {
    match std::env::var(key) {
        Ok(v) if !v.trim().is_empty() => {}
        _ => std::env::set_var(key, value),
    }
}

#[allow(dead_code)]
pub fn origin_of(url: &str) -> Option<String> {
    let (scheme, rest) = url.split_once("://")?;
    if scheme != "http" && scheme != "https" {
        return None;
    }
    let host = rest.split(['/', '?', '#']).next()?.trim();
    if host.is_empty() {
        return None;
    }
    Some(format!("{scheme}://{host}"))
}

pub fn drop_page(page: &mut Browser) -> Result<()> {
    match page.open("about:blank") {
        Ok(()) => {}
        Err(_) => {
            let _ = page.open_with(
                "data:text/html,<!doctype html><html><head></head><body></body></html>",
                GotoOptions {
                    timeout_ms: 2_000,
                    wait_until: WaitUntil::DomContentLoaded,
                },
            );
        }
    }
    let _ = page.gc();
    Ok(())
}

/// Same ready-check as [`Browser::ensure_origin`], but [`play_html`] at
/// `site` instead of a live `get`. Empty `html` uses [`ORIGIN_STUB`].
pub fn ensure_origin_html(page: &mut Browser, site: &str, html: &str) -> Result<bool> {
    if page.origin_ready(site) {
        return Ok(true);
    }
    if page.page_count() == 0 {
        let _ = page.new_page();
    }
    let body = if html.trim().is_empty() {
        ORIGIN_STUB
    } else {
        html
    };
    play_html(page, site, body, 200, PlayOpts::ms(50))?;
    if let Ok(got) = page.html() {
        let cap = body.len().saturating_mul(8).max(16_384);
        if got.len() > cap && got.len() > 32_768 {
            let _ = drop_page(page);
            return Ok(false);
        }
    }
    Ok(page.origin_ready(site))
}

pub fn play(page: &mut Browser, res: &HttpResponse, opts: PlayOpts) -> Result<Play> {
    play_html(page, &res.url, &res.text(), res.status, opts)
}

pub fn play_html(
    page: &mut Browser,
    url: &str,
    html: &str,
    status: u16,
    opts: PlayOpts,
) -> Result<Play> {
    let before = page.cookies().unwrap_or_default();
    let shown = if status == 0 { 200 } else { status };
    // Origin must be the real URL so document.cookie lands in that jar.
    // Body is the one the caller already fetched — no second trip, no SPA.
    // The document stays. Call [`Browser::drop_page`] when you are done.
    page.hook(url)
        .exact()
        .document()
        .fulfill(shown, html)
        .add()?;
    let nav = if opts.nav_ms == 0 { 4_000 } else { opts.nav_ms };
    page.open_with(
        url,
        GotoOptions {
            timeout_ms: nav,
            wait_until: WaitUntil::DomContentLoaded,
        },
    )?;
    let wait = if opts.wait_ms == 0 {
        2_500
    } else {
        opts.wait_ms
    };
    let steps = (wait / 50).max(1);
    let mut changed = false;
    for _ in 0..steps {
        page.pump(50)?;
        let now = page.cookies().unwrap_or_default();
        if now != before {
            changed = true;
            break;
        }
    }
    let committed = page.url().unwrap_or_else(|_| url.to_string());
    Ok(Play {
        url: committed,
        status,
        cookies_changed: changed,
        released: false,
        value: None,
    })
}

/// Protocol environment run. See [`PlayUntil`].
pub fn play_until(page: &mut Browser, res: &HttpResponse, until: &PlayUntil) -> Result<Play> {
    play_html_until(page, &res.url, &res.text(), res.status, until)
}

pub fn play_html_until(
    page: &mut Browser,
    url: &str,
    html: &str,
    status: u16,
    until: &PlayUntil,
) -> Result<Play> {
    let cookie = match until.cookie.as_deref() {
        Some(name) if cookie_name_ok(name) => Some(name),
        Some(_) => {
            return Err(crate::Error {
                kind: crate::ErrorKind::Invalid,
                message: "play cookie name is empty or not a token".into(),
            });
        }
        None => None,
    };
    let function = match until.function.as_deref() {
        Some(name) => Some(js_path(name)?),
        None => None,
    };
    if cookie.is_none() && function.is_none() {
        return Err(crate::Error {
            kind: crate::ErrorKind::Invalid,
            message: "play_until needs a cookie name or a global function".into(),
        });
    }
    // Automation turns these back on for layout and clicks. Protocol does not.
    page.set_resources(crate::Resources::none())?;
    let shown = if status == 0 { 200 } else { status };
    page.hook(url)
        .exact()
        .document()
        .fulfill(shown, html)
        .add()?;
    // Commit the fetched body at this origin. The signal below is the wait,
    // not this navigation and not the first cookie write.
    page.open_with(
        url,
        GotoOptions {
            timeout_ms: until.nav_ms.max(1),
            wait_until: WaitUntil::DomContentLoaded,
        },
    )?;
    let signaled = wait_signal(page, cookie, function.as_deref(), until.wait_ms)?;
    if !signaled {
        if until.release {
            let _ = drop_page(page);
        }
        return Err(crate::Error {
            kind: crate::ErrorKind::Timeout,
            message: "play signal timeout".into(),
        });
    }
    let value = if until.call {
        if let Some(path) = function.as_deref() {
            call_path(page, path)
        } else {
            None
        }
    } else {
        None
    };
    let hit = cookie.map(|name| has_cookie(page, name)).unwrap_or(false);
    if until.release {
        drop_page(page)?;
    }
    Ok(Play {
        url: page.url().unwrap_or_else(|_| url.to_string()),
        status: shown,
        cookies_changed: hit,
        released: until.release,
        value,
    })
}

fn wait_signal(
    page: &mut Browser,
    cookie: Option<&str>,
    function: Option<&str>,
    wait_ms: u32,
) -> Result<bool> {
    let steps = (wait_ms / 50).max(1);
    for _ in 0..steps {
        if signal_ready(page, cookie, function)? {
            return Ok(true);
        }
        page.pump(50)?;
    }
    Ok(signal_ready(page, cookie, function)?)
}

fn signal_ready(page: &mut Browser, cookie: Option<&str>, function: Option<&str>) -> Result<bool> {
    if let Some(name) = cookie {
        if has_cookie(page, name) {
            return Ok(true);
        }
    }
    if let Some(path) = function {
        let expr = format!("(function(){{return typeof {path}===\"function\";}})()");
        if page.eval_json(&expr).unwrap_or_default() == "true" {
            return Ok(true);
        }
    }
    Ok(false)
}

fn has_cookie(page: &mut Browser, name: &str) -> bool {
    page.cookie_list()
        .map(|list| list.iter().any(|cookie| cookie.name == name))
        .unwrap_or(false)
}

fn call_path(page: &mut Browser, path: &str) -> Option<String> {
    let expr = format!(
        "(function(){{try{{var v={path}();if(v==null)return null;return String(v);}}catch(e){{return null;}}}})()"
    );
    let raw = page.eval_json(&expr).ok()?;
    let value: serde_json::Value = serde_json::from_str(&raw).ok()?;
    match value {
        serde_json::Value::String(s) if !s.is_empty() => Some(s),
        _ => None,
    }
}

/// Names the official captcha object uses. The example passes identifiers;
/// the one call that has to be JavaScript stays in the engine binding.
pub struct Callback {
    pub ready: &'static str,
    pub show: &'static str,
    pub success: &'static str,
    pub read: &'static str,
    pub error: &'static str,
}

pub(crate) fn callback_script(
    func: &str,
    arg: &serde_json::Value,
    cb: &Callback,
) -> Result<String> {
    let func = js_path(func)?;
    let ready = one_ident(cb.ready)?;
    let show = one_ident(cb.show)?;
    let success = one_ident(cb.success)?;
    let read = one_ident(cb.read)?;
    let error = one_ident(cb.error)?;
    let arg = arg.to_string();
    Ok(format!(
        "window.__wispVal=null;window.__wispErr=\"\";{func}({arg},function(obj){{window.__wispObj=obj;obj.{ready}(function(){{obj.{show}();}});obj.{success}(function(){{try{{window.__wispVal=obj.{read}();}}catch(e){{window.__wispErr=String(e);}}}});obj.{error}(function(err){{window.__wispErr=String(err&&(err.msg||err.message)||err);}});}});return true;"
    ))
}

pub(crate) fn callback_reset_script(method: &str) -> Result<String> {
    let method = one_ident(method)?;
    Ok(format!(
        "var obj=window.__wispObj;if(obj&&typeof obj.{method}===\"function\"){{obj.{method}();return true;}}return false;"
    ))
}

pub(crate) fn construct_script(
    ctor: &str,
    method: &str,
    options: &serde_json::Value,
    arg: &serde_json::Value,
    hooks: &[&str],
) -> Result<String> {
    let ctor = js_path(ctor)?;
    let method = one_ident(method)?;
    let mut hooks_js = String::new();
    for (i, hook) in hooks.iter().enumerate() {
        if i > 0 {
            hooks_js.push(',');
        }
        hooks_js.push_str(&one_ident(hook)?);
        hooks_js.push_str(":function(){}");
    }
    let options = options.to_string();
    let arg = arg.to_string();
    if hooks_js.is_empty() {
        Ok(format!(
            "return await new {ctor}({options}).{method}({arg})"
        ))
    } else {
        Ok(format!(
            "return await new {ctor}(Object.assign({{{hooks_js}}},{options})).{method}({arg})"
        ))
    }
}

pub(crate) fn one_ident(name: &str) -> Result<String> {
    let ok = !name.is_empty()
        && !name.starts_with(|c: char| c.is_ascii_digit())
        && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
    if ok {
        Ok(name.to_string())
    } else {
        Err(crate::Error {
            kind: crate::ErrorKind::Invalid,
            message: "call name must be an identifier".into(),
        })
    }
}

fn cookie_name_ok(name: &str) -> bool {
    !name.is_empty()
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

pub(crate) fn js_path(name: &str) -> Result<String> {
    if name.is_empty()
        || !name.split('.').all(|part| {
            !part.is_empty() && part.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
        })
    {
        return Err(crate::Error {
            kind: crate::ErrorKind::Invalid,
            message: "play function path must be identifiers".into(),
        });
    }
    Ok(format!("window.{name}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn origin_stub_is_tiny() {
        assert!(ORIGIN_STUB.len() < 128);
        assert!(ORIGIN_STUB.contains("<html>"));
    }

    #[test]
    fn function_path_is_a_window_chain() {
        assert_eq!(js_path("encrypt").unwrap(), "window.encrypt");
        assert_eq!(js_path("TDC.getData").unwrap(), "window.TDC.getData");
        assert!(js_path("").is_err());
        assert!(js_path("a.b()").is_err());
        assert!(cookie_name_ok("_qimei_fingerprint"));
        assert!(!cookie_name_ok("a b"));
    }

    #[test]
    fn callback_script_calls_the_function() {
        let arg = serde_json::json!({"captchaId": "abc", "product": "bind"});
        let script = callback_script(
            "initGeetest4",
            &arg,
            &Callback {
                ready: "onReady",
                show: "showCaptcha",
                success: "onSuccess",
                read: "getValidate",
                error: "onError",
            },
        )
        .unwrap();
        assert!(script.contains("window.initGeetest4("));
        assert!(script.contains("obj.onReady(function(){obj.showCaptcha();})"));
        assert!(script.contains("window.__wispVal=obj.getValidate()"));
        assert!(callback_script(
            "a.b()",
            &arg,
            &Callback {
                ready: "onReady",
                show: "showCaptcha",
                success: "onSuccess",
                read: "getValidate",
                error: "onError",
            }
        )
        .is_err());
        assert!(callback_reset_script("reset")
            .unwrap()
            .contains("obj.reset()"));
        assert!(callback_reset_script("reset()").is_err());
    }

    #[test]
    fn construct_script_is_a_call() {
        let opts = serde_json::json!({"appId": "2088b", "debug": false});
        let arg = serde_json::json!({"body": "ab"});
        let script = construct_script("ParamsSignMain", "sign", &opts, &arg, &["onSign"]).unwrap();
        assert!(script.starts_with("return await new window.ParamsSignMain("));
        assert!(script.contains("onSign:function(){}"));
        assert!(script.contains(".sign("));
        assert!(construct_script("a.b()", "sign", &opts, &arg, &[]).is_err());
        assert!(construct_script("ParamsSignMain", "sign()", &opts, &arg, &[]).is_err());
        assert!(construct_script("ParamsSignMain", "sign", &opts, &arg, &["on sign"]).is_err());
    }

    #[test]
    fn origin_parses_host() {
        assert_eq!(
            origin_of("https://example.com/a?b=1#x").as_deref(),
            Some("https://example.com")
        );
        assert_eq!(
            origin_of("http://127.0.0.1:8080/").as_deref(),
            Some("http://127.0.0.1:8080")
        );
        assert_eq!(origin_of("data:text/html,x"), None);
    }
}
