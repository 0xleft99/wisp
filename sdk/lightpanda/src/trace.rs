use std::cell::UnsafeCell;

use serde::Deserialize;
use serde_json::Value;

use super::{sys, take_buf, Browser, Error, ErrorKind, LpBuf, Result};

#[derive(Clone, Debug, Deserialize)]
struct Dump {
    #[serde(default)]
    http: Vec<DumpHttp>,
    #[serde(default)]
    env: Vec<DumpEnv>,
    #[serde(default)]
    scripts: Vec<ScriptEvent>,
    #[serde(default)]
    failures: Vec<Failure>,
    #[serde(default)]
    media: Vec<MediaItem>,
}

#[derive(Clone, Debug, Deserialize)]
struct DumpHttp {
    id: u64,
    method: String,
    url: String,
    status: u16,
    #[serde(default, rename = "type")]
    resource_type: String,
    #[serde(default)]
    req: DumpSide,
    #[serde(default)]
    res: DumpSide,
    #[serde(default, rename = "error")]
    error_msg: Option<String>,
}

#[derive(Clone, Debug, Default, Deserialize)]
struct DumpSide {
    #[serde(default)]
    headers: serde_json::Map<String, Value>,
    #[serde(default)]
    query: serde_json::Map<String, Value>,
    body: Option<String>,
    #[serde(default, rename = "bodySha256")]
    body_sha256: Option<String>,
}

#[derive(Clone, Debug, Deserialize)]
struct DumpEnv {
    api: String,
    kind: String,
    #[serde(default)]
    args: Option<String>,
    value: String,
    realm: String,
    #[serde(default)]
    count: u32,
}

#[derive(Clone, Debug, Deserialize)]
pub struct ScriptEvent {
    pub kind: ScriptKind,
    pub url: String,
    pub ok: bool,
    #[serde(default)]
    pub preview: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ScriptKind {
    Eval,
    External,
    Inline,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Failure {
    pub kind: FailureKind,
    pub message: String,
    pub url: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum FailureKind {
    Http,
    Eval,
    Console,
    JsError,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AccessKind {
    Get,
    Call,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Realm {
    Window,
    IFrame,
    Worker,
}

#[derive(Clone, Debug)]
pub struct EnvAccess {
    pub api: String,
    pub kind: AccessKind,
    pub args: Option<String>,
    pub value: String,
    pub realm: Realm,
    pub count: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MediaKind {
    Image,
    Audio,
    Video,
    #[serde(other)]
    Other,
}

#[derive(Clone, Debug, Deserialize)]
pub struct MediaItem {
    pub id: u64,
    pub kind: MediaKind,
    pub source: String,
    pub mime: String,
    #[serde(default)]
    pub url: String,
    #[serde(default)]
    pub width: u32,
    #[serde(default)]
    pub height: u32,
    #[serde(default, rename = "sampleRate")]
    pub sample_rate: u32,
    #[serde(default)]
    pub channels: u32,
    #[serde(default)]
    pub samples: u32,
    #[serde(default, rename = "httpId")]
    pub http_id: Option<u64>,
    #[serde(default)]
    pub bytes: usize,
    #[serde(default)]
    pub sha256: String,
    #[serde(default)]
    pub truncated: bool,
    #[serde(default)]
    pub data: String,
    /// Relative path written by `dump_to_dir` (`media/{sha256}`).
    #[serde(default)]
    pub file: String,
}

impl MediaItem {
    /// Raw payload from the `data:` URL.
    pub fn decoded(&self) -> Option<Vec<u8>> {
        decode_data_url(&self.data)
    }
}

pub(crate) struct TraceSnap {
    dump_json: String,
    parsed: Dump,
    env: Vec<EnvAccess>,
}

impl Browser {
    pub fn trace(&mut self) -> Trace<'_> {
        Trace { browser: self }
    }
}

pub struct Trace<'a> {
    browser: &'a mut Browser,
}

impl Trace<'_> {
    pub fn enable(&mut self) -> Result<()> {
        self.browser
            .ok(unsafe { sys::lp_trace_enable(self.browser.raw) })
    }

    pub fn disable(&mut self) -> Result<()> {
        self.browser
            .ok(unsafe { sys::lp_trace_disable(self.browser.raw) })
    }

    pub fn clear(&mut self) -> Result<()> {
        self.browser
            .ok(unsafe { sys::lp_trace_clear(self.browser.raw) })?;
        unsafe {
            *self.browser.snap.get() = None;
        }
        Ok(())
    }

    pub fn dump(&self) -> Result<String> {
        Ok(self.refresh()?.dump_json.clone())
    }

    /// Write the dump (and extracted media files) into `dir`.
    pub fn dump_dir(&mut self, dir: impl AsRef<std::path::Path>) -> Result<()> {
        let dir = dir.as_ref().to_string_lossy();
        self.browser
            .ok(unsafe { sys::lp_trace_dump_dir(self.browser.raw, dir.as_ptr(), dir.len()) })
    }

    /// Write `dump.json` without media `data:` plus `media/{sha256}` files.
    pub fn dump_to_dir(&self, dir: impl AsRef<std::path::Path>) -> Result<()> {
        let dir = dir.as_ref().to_string_lossy();
        self.browser
            .ok(unsafe { sys::lp_trace_dump_dir(self.browser.raw, dir.as_ptr(), dir.len()) })
    }

    pub fn request(&self, url_glob: &str) -> Result<HttpMsg<'_>> {
        let snap = self.refresh()?;
        let idx =
            last_match(&snap.parsed.http, url_glob).ok_or_else(|| not_found(url_glob, snap))?;
        Ok(HttpMsg::new(snap, idx, Side::Req))
    }

    pub fn response(&self, url_glob: &str) -> Result<HttpMsg<'_>> {
        let snap = self.refresh()?;
        let idx =
            last_match(&snap.parsed.http, url_glob).ok_or_else(|| not_found(url_glob, snap))?;
        Ok(HttpMsg::new(snap, idx, Side::Res))
    }

    pub fn requests(&self, url_glob: &str) -> Vec<HttpMsg<'_>> {
        let Ok(snap) = self.refresh() else {
            return Vec::new();
        };
        snap.parsed
            .http
            .iter()
            .enumerate()
            .filter(|(_, h)| glob_match(url_glob, &h.url))
            .map(|(i, _)| HttpMsg::new(snap, i, Side::Req))
            .collect()
    }

    pub fn env(&self) -> EnvView<'_> {
        match self.refresh() {
            Ok(snap) => EnvView {
                accesses: &snap.env,
            },
            Err(_) => EnvView { accesses: &[] },
        }
    }

    pub fn scripts(&self) -> &[ScriptEvent] {
        self.refresh()
            .map(|s| s.parsed.scripts.as_slice())
            .unwrap_or(&[])
    }

    pub fn failures(&self) -> &[Failure] {
        self.refresh()
            .map(|s| s.parsed.failures.as_slice())
            .unwrap_or(&[])
    }

    pub fn media(&self) -> &[MediaItem] {
        self.refresh()
            .map(|s| s.parsed.media.as_slice())
            .unwrap_or(&[])
    }

    fn refresh(&self) -> Result<&TraceSnap> {
        let mut buf = LpBuf::default();
        let rc = unsafe { sys::lp_trace_dump(self.browser.raw, &mut buf) };
        self.browser.ok(rc)?;
        let json = take_buf(buf);
        let parsed: Dump = serde_json::from_str(&json).map_err(|err| Error {
            kind: ErrorKind::Internal,
            message: format!("trace dump json: {err}"),
        })?;
        let env = parsed
            .env
            .iter()
            .map(|e| EnvAccess {
                api: e.api.clone(),
                kind: if e.kind == "call" {
                    AccessKind::Call
                } else {
                    AccessKind::Get
                },
                args: e.args.clone(),
                value: e.value.clone(),
                realm: match e.realm.as_str() {
                    "iframe" => Realm::IFrame,
                    "worker" => Realm::Worker,
                    _ => Realm::Window,
                },
                count: e.count.max(1),
            })
            .collect();
        unsafe {
            *self.browser.snap.get() = Some(Box::new(TraceSnap {
                dump_json: json,
                parsed,
                env,
            }));
            Ok((*self.browser.snap.get()).as_ref().unwrap())
        }
    }
}

#[derive(Clone, Copy)]
enum Side {
    Req,
    Res,
}

pub struct HttpMsg<'a> {
    pub id: u64,
    pub url: &'a str,
    pub method: &'a str,
    pub resource_type: &'a str,
    pub status: u16,
    pub error_msg: Option<&'a str>,
    rec: &'a DumpHttp,
    side: Side,
}

impl HttpMsg<'_> {
    fn new(snap: &TraceSnap, idx: usize, side: Side) -> HttpMsg<'_> {
        let rec = &snap.parsed.http[idx];
        HttpMsg {
            id: rec.id,
            url: &rec.url,
            method: &rec.method,
            resource_type: &rec.resource_type,
            status: rec.status,
            error_msg: rec.error_msg.as_deref(),
            rec,
            side,
        }
    }

    fn side(&self) -> &DumpSide {
        match self.side {
            Side::Req => &self.rec.req,
            Side::Res => &self.rec.res,
        }
    }

    pub fn header(&self, name: &str) -> Result<&str> {
        for (k, v) in &self.side().headers {
            if k.eq_ignore_ascii_case(name) {
                if let Some(s) = v.as_str() {
                    return Ok(s);
                }
                return Ok("");
            }
        }
        Err(Error {
            kind: ErrorKind::NotFound,
            message: format!("header '{name}' not on {}", self.url),
        })
    }

    pub fn query(&self, key: &str) -> Result<&str> {
        match self.rec.req.query.get(key).and_then(|v| v.as_str()) {
            Some(v) => Ok(v),
            None => Err(Error {
                kind: ErrorKind::NotFound,
                message: format!("query '{key}' not on {}", self.url),
            }),
        }
    }

    pub fn form(&self, key: &str) -> Result<&str> {
        let body = self.rec.req.body.as_deref().unwrap_or("");
        for pair in body.split('&') {
            let (k, v) = pair.split_once('=').unwrap_or((pair, ""));
            if k == key {
                return Ok(v);
            }
        }
        Err(Error {
            kind: ErrorKind::NotFound,
            message: format!("form '{key}' not on {}", self.url),
        })
    }

    pub fn json(&self, path: &str) -> Result<String> {
        let raw = self.side().body.as_deref().ok_or_else(|| Error {
            kind: ErrorKind::NotFound,
            message: format!("no text body on {}", self.url),
        })?;
        let value: Value = serde_json::from_str(raw).map_err(|err| Error {
            kind: ErrorKind::Invalid,
            message: format!("body is not json: {err}"),
        })?;
        let mut cur = &value;
        if !path.is_empty() {
            for part in path.split('.') {
                cur = match cur {
                    Value::Object(map) => map.get(part).ok_or_else(|| Error {
                        kind: ErrorKind::NotFound,
                        message: format!("json path '{path}' missing '{part}' on {}", self.url),
                    })?,
                    Value::Array(arr) => {
                        let i: usize = part.parse().map_err(|_| Error {
                            kind: ErrorKind::NotFound,
                            message: format!("json path '{path}' bad index '{part}'"),
                        })?;
                        arr.get(i).ok_or_else(|| Error {
                            kind: ErrorKind::NotFound,
                            message: format!("json path '{path}' index {i} on {}", self.url),
                        })?
                    }
                    _ => {
                        return Err(Error {
                            kind: ErrorKind::NotFound,
                            message: format!("json path '{path}' not on {}", self.url),
                        })
                    }
                };
            }
        }
        Ok(match cur {
            Value::String(s) => s.clone(),
            other => other.to_string(),
        })
    }

    pub fn body(&self) -> Option<&str> {
        self.side().body.as_deref()
    }

    pub fn body_sha256(&self) -> Option<&str> {
        self.side().body_sha256.as_deref()
    }
}

pub struct EnvView<'a> {
    accesses: &'a [EnvAccess],
}

impl EnvView<'_> {
    pub fn was_read(&self, api: &str) -> bool {
        self.accesses.iter().any(|a| a.api == api)
    }

    pub fn value(&self, api: &str) -> Option<&str> {
        self.accesses
            .iter()
            .rev()
            .find(|a| a.api == api)
            .map(|a| a.value.as_str())
    }

    pub fn count(&self, api: &str) -> u32 {
        self.accesses
            .iter()
            .find(|a| a.api == api)
            .map(|a| a.count)
            .unwrap_or(0)
    }

    pub fn reads(&self) -> &[EnvAccess] {
        self.accesses
    }
}

fn last_match(http: &[DumpHttp], glob: &str) -> Option<usize> {
    http.iter()
        .enumerate()
        .rev()
        .find(|(_, h)| glob_match(glob, &h.url))
        .map(|(i, _)| i)
}

fn decode_data_url(data: &str) -> Option<Vec<u8>> {
    let payload = data.strip_prefix("data:")?;
    let comma = payload.find(',')?;
    let meta = &payload[..comma];
    let body = &payload[comma + 1..];
    if meta.contains(";base64") {
        decode_b64(body)
    } else {
        Some(body.as_bytes().to_vec())
    }
}

fn decode_b64(src: &str) -> Option<Vec<u8>> {
    fn val(c: u8) -> Option<u8> {
        Some(match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return None,
        })
    }
    let clean: Vec<u8> = src.bytes().filter(|b| !b.is_ascii_whitespace()).collect();
    if clean.is_empty() {
        return Some(Vec::new());
    }
    let mut out = Vec::with_capacity(clean.len() / 4 * 3);
    let mut i = 0;
    while i < clean.len() {
        if clean[i] == b'=' {
            break;
        }
        let a = val(clean[i])?;
        let b = val(*clean.get(i + 1)?)?;
        out.push((a << 2) | (b >> 4));
        match clean.get(i + 2) {
            None | Some(&b'=') => break,
            Some(&c) => {
                let c = val(c)?;
                out.push((b << 4) | (c >> 2));
                match clean.get(i + 3) {
                    None | Some(&b'=') => break,
                    Some(&d) => out.push((c << 6) | val(d)?),
                }
            }
        }
        i += 4;
    }
    Some(out)
}

fn not_found(glob: &str, snap: &TraceSnap) -> Error {
    let mut seen = String::new();
    for (i, h) in snap.parsed.http.iter().enumerate() {
        if i > 0 {
            seen.push_str(", ");
        }
        seen.push_str(&h.url);
    }
    if seen.is_empty() {
        seen.push_str("(none)");
    }
    Error {
        kind: ErrorKind::NotFound,
        message: format!("no request matching '{glob}'; seen: {seen}"),
    }
}

/// `*` one path segment, `**` across segments. Matches full URL or path.
pub fn glob_match(pat: &str, url: &str) -> bool {
    if match_glob(pat.as_bytes(), url.as_bytes()) {
        return true;
    }
    let path = url_path(url);
    if match_glob(pat.as_bytes(), path.as_bytes()) {
        return true;
    }
    let stripped = path.strip_prefix('/').unwrap_or(path);
    match_glob(pat.as_bytes(), stripped.as_bytes())
}

fn url_path(url: &str) -> &str {
    let rest = if let Some(i) = url.find("://") {
        &url[i + 3..]
    } else {
        url
    };
    if let Some(slash) = rest.find('/') {
        let path = &rest[slash..];
        path.split(['?', '#']).next().unwrap_or(path)
    } else {
        "/"
    }
}

fn match_glob(pat: &[u8], text: &[u8]) -> bool {
    if pat.is_empty() {
        return text.is_empty();
    }
    if pat.len() >= 2 && pat[0] == b'*' && pat[1] == b'*' {
        let rest = if pat.len() > 2 && pat[2] == b'/' {
            &pat[3..]
        } else {
            &pat[2..]
        };
        if rest.is_empty() {
            return true;
        }
        let mut i = 0;
        while i <= text.len() {
            if match_glob(rest, &text[i..]) {
                return true;
            }
            i += 1;
        }
        return false;
    }
    if pat[0] == b'*' {
        let rest = &pat[1..];
        let mut i = 0;
        while i <= text.len() && (i == 0 || text[i - 1] != b'/') {
            if i < text.len() && text[i] == b'/' && !rest.is_empty() && rest[0] != b'/' {
                break;
            }
            if match_glob(rest, &text[i..]) {
                return true;
            }
            if i < text.len() && text[i] == b'/' {
                break;
            }
            i += 1;
        }
        return false;
    }
    if text.is_empty() || pat[0] != text[0] {
        return false;
    }
    match_glob(&pat[1..], &text[1..])
}

impl Browser {
    pub(crate) fn empty_snap() -> UnsafeCell<Option<Box<TraceSnap>>> {
        UnsafeCell::new(None)
    }
}

#[cfg(test)]
mod tests {
    use super::{decode_data_url, glob_match};

    #[test]
    fn data_url_roundtrip() {
        let png = decode_data_url(
            "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==",
        )
        .unwrap();
        assert!(png.starts_with(b"\x89PNG"));
    }

    #[test]
    fn glob_path_and_url() {
        assert!(glob_match("**/login", "https://ex.com/a/login"));
        assert!(glob_match("**/login", "/a/login"));
        assert!(glob_match("**/login", "https://ex.com/a/login?x=1"));
        assert!(!glob_match("**/login", "https://ex.com/a/login/extra"));
        assert!(glob_match("*.js", "https://ex.com/app.js"));
        assert!(
            !glob_match("*.js", "https://ex.com/a/app.js"),
            "*.js must not cross slashes"
        );
        assert!(glob_match("**/*.js", "https://ex.com/a/app.js"));
    }
}
