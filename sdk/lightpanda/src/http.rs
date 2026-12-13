//! Protocol HTTP through the engine (TLS / H2 / cookie jar / extra headers).
//! This is the reqwest replacement: same session as `goto` / `fill`.

use std::borrow::Cow;
use std::collections::BTreeMap;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::html::{Html, HtmlNode};
use crate::net::{parse_json, HeaderMap};
use crate::{sys, take_buf, take_bytes, Browser, Error, ErrorKind, LpBuf, Result};

#[derive(Clone, Debug)]
pub struct HttpResponse {
    pub ok: bool,
    pub status: u16,
    pub url: String,
    pub headers: HeaderMap,
    pub body: Vec<u8>,
}

impl HttpResponse {
    pub fn text(&self) -> Cow<'_, str> {
        String::from_utf8_lossy(&self.body)
    }

    pub fn bytes(&self) -> &[u8] {
        &self.body
    }

    pub fn json(&self) -> Result<serde_json::Value> {
        serde_json::from_slice(&self.body).map_err(|err| Error {
            kind: ErrorKind::Invalid,
            message: format!("json: {err}"),
        })
    }

    pub fn html(&self) -> Html {
        Html::parse(self.text().into_owned())
    }

    pub fn ele(&self, sel: &str) -> Option<HtmlNode> {
        self.html().ele(sel)
    }

    pub fn eles(&self, sel: &str) -> Vec<HtmlNode> {
        self.html().eles(sel)
    }

    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers.get(name)
    }

    pub fn error_for_status(self) -> Result<Self> {
        if self.status >= 400 {
            return Err(Error {
                kind: ErrorKind::Navigate,
                message: format!("http {}", self.status),
            });
        }
        Ok(self)
    }
}

#[derive(Deserialize)]
struct HttpMeta {
    #[serde(default)]
    ok: bool,
    #[serde(default)]
    status: u16,
    #[serde(default)]
    url: String,
    #[serde(default)]
    headers: HeaderMap,
}

/// Wire format sent to `lp_http`. Capture / replay a request as JSON.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct HttpSpec {
    #[serde(default = "default_method")]
    pub method: String,
    pub url: String,
    #[serde(default)]
    pub headers: BTreeMap<String, String>,
    #[serde(default)]
    pub query: BTreeMap<String, String>,
    #[serde(default)]
    pub body: Option<String>,
    #[serde(default)]
    pub body_b64: Option<String>,
    #[serde(default)]
    pub timeout_ms: u32,
}

fn default_method() -> String {
    "GET".into()
}

impl HttpSpec {
    pub fn new(method: impl Into<String>, url: impl Into<String>) -> Self {
        Self {
            method: method.into(),
            url: url.into(),
            ..Self::default()
        }
    }

    pub fn from_value(v: &serde_json::Value) -> Result<Self> {
        serde_json::from_value(v.clone()).map_err(|err| Error {
            kind: ErrorKind::Invalid,
            message: format!("http spec: {err}"),
        })
    }

    pub fn send(&self, browser: &mut Browser) -> Result<HttpResponse> {
        let mut spec = self.clone();
        if !spec.query.is_empty() {
            spec.url = append_query(&spec.url, spec.query.iter());
            spec.query.clear();
        }
        let raw = serde_json::to_string(&spec).map_err(|err| Error {
            kind: ErrorKind::Invalid,
            message: format!("http spec: {err}"),
        })?;
        let mut meta = LpBuf::default();
        let mut body_buf = LpBuf::default();
        browser.ok(unsafe {
            sys::lp_http(
                browser.raw,
                raw.as_ptr(),
                raw.len(),
                &mut meta,
                &mut body_buf,
            )
        })?;
        let meta_s = take_buf(meta);
        let bytes = take_bytes(body_buf);
        let parsed: HttpMeta = parse_json(&meta_s, "http")?;
        Ok(HttpResponse {
            ok: parsed.ok,
            status: parsed.status,
            url: parsed.url,
            headers: parsed.headers,
            body: bytes,
        })
    }
}

/// View over a live `Browser` that issues HTTP with the same jar.
pub struct Http<'a> {
    browser: &'a mut Browser,
}

impl<'a> Http<'a> {
    pub(crate) fn new(browser: &'a mut Browser) -> Self {
        Self { browser }
    }

    pub fn get(&mut self, url: &str) -> Result<HttpResponse> {
        HttpSpec::new("GET", url).send(self.browser)
    }

    pub fn post(&mut self, url: &str, body: impl AsRef<[u8]>) -> Result<HttpResponse> {
        RequestBuilder {
            browser: self.browser,
            spec: HttpSpec::new("POST", url),
            err: None,
        }
        .bytes(body.as_ref())
        .send()
    }

    pub fn post_json(&mut self, url: &str, body: &serde_json::Value) -> Result<HttpResponse> {
        RequestBuilder {
            browser: self.browser,
            spec: HttpSpec::new("POST", url),
            err: None,
        }
        .json(body)
        .send()
    }

    pub fn put(&'a mut self, url: &str) -> RequestBuilder<'a> {
        self.req("PUT", url)
    }

    pub fn patch(&'a mut self, url: &str) -> RequestBuilder<'a> {
        self.req("PATCH", url)
    }

    pub fn delete(&'a mut self, url: &str) -> RequestBuilder<'a> {
        self.req("DELETE", url)
    }

    pub fn head(&'a mut self, url: &str) -> RequestBuilder<'a> {
        self.req("HEAD", url)
    }

    pub fn options(&'a mut self, url: &str) -> RequestBuilder<'a> {
        self.req("OPTIONS", url)
    }

    pub fn req(
        &'a mut self,
        method: impl Into<String>,
        url: impl Into<String>,
    ) -> RequestBuilder<'a> {
        RequestBuilder {
            browser: self.browser,
            spec: HttpSpec::new(method, url),
            err: None,
        }
    }

    pub fn send(&mut self, spec: &HttpSpec) -> Result<HttpResponse> {
        spec.send(self.browser)
    }

    pub fn send_json(&mut self, v: &serde_json::Value) -> Result<HttpResponse> {
        HttpSpec::from_value(v)?.send(self.browser)
    }

    pub fn request(
        &mut self,
        method: &str,
        url: &str,
        body: Option<&str>,
        headers: &[(&str, &str)],
    ) -> Result<HttpResponse> {
        let mut spec = HttpSpec::new(method, url);
        spec.body = body.map(str::to_string);
        for (k, v) in headers {
            spec.headers.insert((*k).into(), (*v).into());
        }
        spec.send(self.browser)
    }
}

/// Fluent request. Same engine as the page — not reqwest.
pub struct RequestBuilder<'a> {
    browser: &'a mut Browser,
    spec: HttpSpec,
    err: Option<Error>,
}

impl<'a> RequestBuilder<'a> {
    pub fn header(mut self, name: impl Into<String>, value: impl Into<String>) -> Self {
        self.spec.headers.insert(name.into(), value.into());
        self
    }

    pub fn headers<I, K, V>(mut self, headers: I) -> Self
    where
        I: IntoIterator<Item = (K, V)>,
        K: Into<String>,
        V: Into<String>,
    {
        for (k, v) in headers {
            self.spec.headers.insert(k.into(), v.into());
        }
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
        self.header("Authorization", format!("Bearer {}", token.as_ref()))
    }

    pub fn basic(self, user: impl AsRef<str>, pass: impl AsRef<str>) -> Self {
        let raw = format!("{}:{}", user.as_ref(), pass.as_ref());
        self.header(
            "Authorization",
            format!("Basic {}", b64_std(raw.as_bytes())),
        )
    }

    pub fn body(mut self, text: impl Into<String>) -> Self {
        self.spec.body = Some(text.into());
        self.spec.body_b64 = None;
        self
    }

    /// Raw bytes. Always sent as base64 so ciphertext is not rewritten as text.
    pub fn bytes(mut self, bytes: impl AsRef<[u8]>) -> Self {
        self.spec.body = None;
        self.spec.body_b64 = Some(b64_std(bytes.as_ref()));
        self
    }

    pub fn body_bytes(self, bytes: impl AsRef<[u8]>) -> Self {
        self.bytes(bytes)
    }

    /// Whole request body is the file.
    pub fn file(mut self, path: impl AsRef<Path>) -> Self {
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

    /// Multipart field from a file path.
    pub fn upload(mut self, field: impl Into<String>, path: impl AsRef<Path>) -> Self {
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
        let body = form_encode(fields);
        self.form_bytes(body.as_bytes())
    }

    pub fn form_bytes(self, body: &[u8]) -> Self {
        self.header("Content-Type", "application/x-www-form-urlencoded")
            .body_bytes(body)
    }

    pub fn multipart(self, form: Multipart) -> Self {
        let (body, ctype) = form.finish();
        self.header("Content-Type", ctype).body_bytes(body)
    }

    pub fn spec(self) -> HttpSpec {
        self.spec
    }

    pub fn send(self) -> Result<HttpResponse> {
        if let Some(err) = self.err {
            return Err(err);
        }
        self.spec.send(self.browser)
    }
}

/// `multipart/form-data` built in Rust (no Node).
#[derive(Clone, Debug, Default)]
pub struct Multipart {
    fields: Vec<(String, Vec<u8>, Option<(String, String)>)>,
}

impl Multipart {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn text(mut self, name: impl Into<String>, value: impl Into<String>) -> Self {
        self.fields
            .push((name.into(), value.into().into_bytes(), None));
        self
    }

    pub fn file(
        mut self,
        name: impl Into<String>,
        filename: impl Into<String>,
        bytes: impl AsRef<[u8]>,
    ) -> Self {
        self.fields.push((
            name.into(),
            bytes.as_ref().to_vec(),
            Some((filename.into(), "application/octet-stream".into())),
        ));
        self
    }

    pub fn into_parts(self) -> (Vec<u8>, String) {
        self.finish()
    }

    fn finish(&self) -> (Vec<u8>, String) {
        let boundary = format!("----wisp{id:016x}", id = self as *const Self as usize);
        let mut out = Vec::new();
        for (name, data, file) in &self.fields {
            out.extend_from_slice(b"--");
            out.extend_from_slice(boundary.as_bytes());
            out.extend_from_slice(b"\r\nContent-Disposition: form-data; name=\"");
            out.extend_from_slice(name.as_bytes());
            out.extend_from_slice(b"\"");
            if let Some((filename, mime)) = file {
                out.extend_from_slice(b"; filename=\"");
                out.extend_from_slice(filename.as_bytes());
                out.extend_from_slice(b"\"\r\nContent-Type: ");
                out.extend_from_slice(mime.as_bytes());
            }
            out.extend_from_slice(b"\r\n\r\n");
            out.extend_from_slice(data);
            out.extend_from_slice(b"\r\n");
        }
        out.extend_from_slice(b"--");
        out.extend_from_slice(boundary.as_bytes());
        out.extend_from_slice(b"--\r\n");
        (out, format!("multipart/form-data; boundary={boundary}"))
    }
}

/// Headers written in one place. Chained `.header()` still works.
///
/// ```
/// # use wisp::headers;
/// let origin = "https://example.com";
/// let pairs = headers! {
///     "Origin": origin,
///     "Referer": "https://example.com/",
/// };
/// assert_eq!(pairs[0].0, "Origin");
/// ```
#[macro_export]
macro_rules! headers {
    ($($name:literal : $value:expr),* $(,)?) => {{
        let mut pairs: ::std::vec::Vec<(::std::string::String, ::std::string::String)> =
            ::std::vec::Vec::new();
        $(
            pairs.push((
                ::std::convert::Into::<::std::string::String>::into($name),
                ::std::string::ToString::to_string(&$value),
            ));
        )*
        pairs
    }};
}

/// Query pairs written in one place. Chained `.query()` still works.
///
/// ```
/// # use wisp::queries;
/// let aid = "100";
/// let pairs = queries! {
///     "aid": aid,
///     "protocol": "https",
/// };
/// assert_eq!(pairs.len(), 2);
/// ```
#[macro_export]
macro_rules! queries {
    ($($name:literal : $value:expr),* $(,)?) => {
        $crate::headers!($($name : $value),*)
    };
}

pub(crate) fn append_query<'a, I>(url: &str, pairs: I) -> String
where
    I: IntoIterator<Item = (&'a String, &'a String)>,
{
    let extra = form_encode(pairs.into_iter().map(|(k, v)| (k.as_str(), v.as_str())));
    if extra.is_empty() {
        return url.to_string();
    }
    if url.contains('?') {
        format!("{url}&{extra}")
    } else {
        format!("{url}?{extra}")
    }
}

pub(crate) fn form_encode<I, K, V>(fields: I) -> String
where
    I: IntoIterator<Item = (K, V)>,
    K: AsRef<str>,
    V: AsRef<str>,
{
    let mut out = String::new();
    for (k, v) in fields {
        if !out.is_empty() {
            out.push('&');
        }
        out.push_str(&urlencode(k.as_ref()));
        out.push('=');
        out.push_str(&urlencode(v.as_ref()));
    }
    out
}

fn urlencode(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char);
            }
            b' ' => out.push('+'),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

pub(crate) fn b64_std(bytes: &[u8]) -> String {
    const T: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    let mut i = 0;
    while i < bytes.len() {
        let b0 = bytes[i];
        let b1 = bytes.get(i + 1).copied();
        let b2 = bytes.get(i + 2).copied();
        out.push(T[(b0 >> 2) as usize] as char);
        out.push(T[(((b0 & 3) << 4) | (b1.unwrap_or(0) >> 4)) as usize] as char);
        if b1.is_none() {
            out.push_str("==");
        } else {
            out.push(T[(((b1.unwrap() & 0x0f) << 2) | (b2.unwrap_or(0) >> 6)) as usize] as char);
            if b2.is_none() {
                out.push('=');
            } else {
                out.push(T[(b2.unwrap() & 0x3f) as usize] as char);
            }
        }
        i += 3;
    }
    out
}

impl Browser {
    pub fn http(&mut self) -> Http<'_> {
        Http::new(self)
    }

    /// Protocol GET. Does not change the current document. Browser navigation is [`Browser::open`].
    pub fn get(&mut self, url: &str) -> Result<HttpResponse> {
        self.req("GET", url).send()
    }

    pub fn post(&mut self, url: &str) -> RequestBuilder<'_> {
        self.req("POST", url)
    }

    pub fn put(&mut self, url: &str) -> RequestBuilder<'_> {
        self.req("PUT", url)
    }

    pub fn delete(&mut self, url: &str) -> RequestBuilder<'_> {
        self.req("DELETE", url)
    }

    pub fn head(&mut self, url: &str) -> RequestBuilder<'_> {
        self.req("HEAD", url)
    }

    /// Protocol request on this session (same jar as [`Browser::open`]).
    pub fn req(&mut self, method: impl Into<String>, url: impl Into<String>) -> RequestBuilder<'_> {
        RequestBuilder {
            browser: self,
            spec: HttpSpec::new(method, url),
            err: None,
        }
    }

    pub(crate) fn http_req(
        &mut self,
        method: &str,
        url: &str,
        body: Option<&str>,
        headers: &[(&str, &str)],
    ) -> Result<HttpResponse> {
        let mut spec = HttpSpec::new(method, url);
        spec.body = body.map(str::to_string);
        for (k, v) in headers {
            spec.headers.insert((*k).into(), (*v).into());
        }
        spec.send(self)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn query_and_form() {
        let q = append_query(
            "https://ex.com/a",
            [("p".into(), "1 2".into())].iter().map(|(k, v)| (k, v)),
        );
        assert_eq!(q, "https://ex.com/a?p=1+2");
        assert_eq!(form_encode([("a", "x&y")]), "a=x%26y");
    }

    #[test]
    fn spec_roundtrip() {
        let spec = HttpSpec::from_value(&serde_json::json!({
            "method": "PATCH",
            "url": "https://ex.com",
            "headers": {"X-A": "1"},
            "body": "{}",
        }))
        .unwrap();
        assert_eq!(spec.method, "PATCH");
        assert_eq!(spec.headers.get("X-A").map(String::as_str), Some("1"));
    }

    #[test]
    fn b64_and_multipart() {
        assert_eq!(b64_std(b"hi"), "aGk=");
        let (body, ctype) = Multipart::new().text("k", "v").finish();
        assert!(ctype.contains("multipart/form-data"));
        assert!(std::str::from_utf8(&body).unwrap().contains("name=\"k\""));
    }
}
