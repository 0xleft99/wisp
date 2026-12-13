//! One OS process per business.
//!
//! The engine keeps a single fingerprint snapshot, and it applies timezone,
//! locale and the HTTP/2 profile with process-wide calls. Two businesses in
//! one process take turns on that overlay ([`crate::Hub`]). [`Fleet`] starts
//! a worker process per name so they run at the same time. Each worker is
//! one isolate.
//!
//! `Fleet` prefers the `wisp-worker` binary (`WISP_WORKER_BIN`,
//! `CARGO_BIN_EXE_wisp_worker`, or next to / above the current executable).
//! Otherwise it re-executes the current program with `WISP_WORKER=1`, and
//! [`enter_worker`] at the top of `main` takes that process.

use std::collections::BTreeMap;
use std::io::{BufReader, Read, Write};
use std::path::PathBuf;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::{Arc, Mutex};

use serde::{Deserialize, Serialize};

use crate::http::b64_std;
use crate::net::HeaderMap;
use crate::{Browser, Error, ErrorKind, Fingerprint, HttpResponse, Result};

const MAX_FRAME: usize = 16 * 1024 * 1024;

/// Start the worker loop when this process was re-executed by [`Fleet`].
///
/// Call this before any other work in `main`. Returns `false` in the parent.
/// In the worker it runs the engine and then exits the process.
pub fn enter_worker() -> bool {
    if std::env::var_os("WISP_WORKER").is_none() {
        return false;
    }
    let code = match worker_main() {
        Ok(()) => 0,
        Err(err) => {
            eprintln!("wisp worker: {err}");
            1
        }
    };
    std::process::exit(code);
}

/// Engine loop used by the `wisp-worker` binary and by [`enter_worker`].
pub fn worker_main() -> Result<()> {
    std::env::remove_var("WISP_WORKER");
    let mut stdout = std::io::stdout().lock();
    let mut browser = match launch_browser() {
        Ok(browser) => browser,
        Err(err) => {
            write_reply(&mut stdout, &Reply::fail(0, err.to_string()))?;
            return Err(err);
        }
    };
    write_reply(&mut stdout, &Reply::ready())?;

    let stdin = std::io::stdin();
    let mut stdin = stdin.lock();
    loop {
        let raw = match read_frame(&mut stdin) {
            Ok(raw) => raw,
            Err(err) if err.kind() == std::io::ErrorKind::UnexpectedEof => return Ok(()),
            Err(err) => {
                return Err(Error {
                    kind: ErrorKind::Internal,
                    message: err.to_string(),
                })
            }
        };
        let call: Call = match serde_json::from_slice(&raw) {
            Ok(call) => call,
            Err(err) => {
                write_reply(&mut stdout, &Reply::fail(0, err.to_string()))?;
                continue;
            }
        };
        if call.op == "shutdown" {
            write_reply(&mut stdout, &Reply::bare_ok(call.id))?;
            return Ok(());
        }
        let reply = dispatch(&mut browser, call);
        write_reply(&mut stdout, &reply)?;
    }
}

fn launch_browser() -> Result<Browser> {
    let protocol = std::env::var("WISP_PROTOCOL").ok().as_deref() != Some("0");
    let mut builder = Browser::defaults();
    if protocol {
        builder = builder.protocol();
    }
    builder.launch()
}

/// Named worker processes. The same name returns the same process.
#[derive(Clone, Default)]
pub struct Fleet {
    slots: Arc<Mutex<BTreeMap<String, Business>>>,
}

impl Fleet {
    pub fn new() -> Self {
        Self::default()
    }

    /// Start `name` if needed. Later calls with the same name reuse it;
    /// later options are ignored.
    pub fn business(&self, name: impl AsRef<str>, opts: BusinessOpts) -> Result<Business> {
        let name = name.as_ref();
        if name.is_empty() || name.bytes().any(|b| b == 0 || b == b'\n' || b == b'\r') {
            return Err(Error {
                kind: ErrorKind::Invalid,
                message: "business name is empty".into(),
            });
        }
        {
            let map = self.slots.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(existing) = map.get(name) {
                return Ok(existing.clone());
            }
        }
        let created = Business::start(name, &opts)?;
        let mut map = self.slots.lock().unwrap_or_else(|e| e.into_inner());
        Ok(map.entry(name.to_string()).or_insert(created).clone())
    }

    pub fn has(&self, name: &str) -> bool {
        self.slots
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .contains_key(name)
    }

    pub fn names(&self) -> Vec<String> {
        self.slots
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .keys()
            .cloned()
            .collect()
    }

    /// Drop the fleet's handle. The process exits when the last [`Business`]
    /// clone is dropped.
    pub fn detach(&self, name: &str) {
        self.slots
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(name);
    }
}

/// Options for one worker process.
#[derive(Clone, Debug)]
pub struct BusinessOpts {
    pub fingerprint: Option<Fingerprint>,
    pub user_agent: Option<String>,
    pub proxy: Option<String>,
    pub headers: Vec<(String, String)>,
    /// Fingerprint + HTTP, 64MB heap, images / iframes / workers / stylesheets off.
    pub protocol: bool,
}

impl Default for BusinessOpts {
    fn default() -> Self {
        Self {
            fingerprint: None,
            user_agent: None,
            proxy: None,
            headers: Vec::new(),
            protocol: true,
        }
    }
}

impl BusinessOpts {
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

    pub fn header(mut self, name: impl Into<String>, value: impl Into<String>) -> Self {
        self.headers.push((name.into(), value.into()));
        self
    }

    pub fn protocol(mut self, on: bool) -> Self {
        self.protocol = on;
        self
    }
}

/// One business: its own process, isolate, fingerprint and cookie jar.
#[derive(Clone)]
pub struct Business {
    name: String,
    pid: u32,
    io: Arc<Mutex<Proc>>,
}

impl Business {
    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn pid(&self) -> u32 {
        self.pid
    }

    pub fn get(&self, url: &str) -> Result<HttpResponse> {
        self.request("GET", url, &[], &[])
    }

    pub fn request(
        &self,
        method: &str,
        url: &str,
        body: &[u8],
        headers: &[(&str, &str)],
    ) -> Result<HttpResponse> {
        let reply = self.roundtrip(Call {
            op: "req".into(),
            method: method.into(),
            url: url.into(),
            body_b64: if body.is_empty() {
                String::new()
            } else {
                b64_std(body)
            },
            headers: headers
                .iter()
                .map(|(k, v)| ((*k).to_string(), (*v).to_string()))
                .collect(),
            ..Call::default()
        })?;
        Ok(HttpResponse {
            ok: reply.flag,
            status: reply.status,
            url: reply.url,
            headers: HeaderMap {
                items: reply.headers,
            },
            body: decode_b64(&reply.body_b64)?,
        })
    }

    pub fn open(&self, url: &str) -> Result<()> {
        self.roundtrip(Call {
            op: "open".into(),
            url: url.into(),
            ..Call::default()
        })?;
        Ok(())
    }

    pub fn eval(&self, script: &str) -> Result<String> {
        Ok(self
            .roundtrip(Call {
                op: "eval".into(),
                script: script.into(),
                ..Call::default()
            })?
            .text)
    }

    pub fn eval_json(&self, script: &str) -> Result<String> {
        Ok(self
            .roundtrip(Call {
                op: "eval_json".into(),
                script: script.into(),
                ..Call::default()
            })?
            .text)
    }

    pub fn cookies(&self) -> Result<String> {
        Ok(self
            .roundtrip(Call {
                op: "cookies".into(),
                ..Call::default()
            })?
            .text)
    }

    pub fn add_cookies(&self, domain: &str, cookies: serde_json::Value) -> Result<()> {
        self.roundtrip(Call {
            op: "add_cookies".into(),
            domain: domain.into(),
            cookies,
            ..Call::default()
        })?;
        Ok(())
    }

    pub fn replace_cookies(&self, domain: &str, cookies: serde_json::Value) -> Result<()> {
        self.roundtrip(Call {
            op: "replace_cookies".into(),
            domain: domain.into(),
            cookies,
            ..Call::default()
        })?;
        Ok(())
    }

    pub fn ensure_origin_html(&self, site: &str, html: &str) -> Result<bool> {
        Ok(self
            .roundtrip(Call {
                op: "ensure_origin_html".into(),
                url: site.into(),
                html: html.into(),
                ..Call::default()
            })?
            .flag)
    }

    pub fn set_extra_header(&self, name: &str, value: &str) -> Result<()> {
        self.roundtrip(Call {
            op: "header".into(),
            name: name.into(),
            value: value.into(),
            ..Call::default()
        })?;
        Ok(())
    }

    pub fn gc(&self) -> Result<()> {
        self.roundtrip(Call {
            op: "gc".into(),
            ..Call::default()
        })?;
        Ok(())
    }

    fn start(name: &str, opts: &BusinessOpts) -> Result<Self> {
        let proc = spawn_proc(name, opts)?;
        let pid = proc.child.id();
        let biz = Self {
            name: name.to_string(),
            pid,
            io: Arc::new(Mutex::new(proc)),
        };
        if let Some(fp) = &opts.fingerprint {
            biz.roundtrip(Call {
                op: "fingerprint".into(),
                fingerprint: fp.as_json(),
                ..Call::default()
            })?;
        }
        if let Some(ua) = &opts.user_agent {
            biz.roundtrip(Call {
                op: "user_agent".into(),
                value: ua.clone(),
                ..Call::default()
            })?;
        }
        if let Some(proxy) = &opts.proxy {
            biz.roundtrip(Call {
                op: "proxy".into(),
                value: proxy.clone(),
                ..Call::default()
            })?;
        }
        for (name, value) in &opts.headers {
            biz.set_extra_header(name, value)?;
        }
        Ok(biz)
    }

    fn roundtrip(&self, mut call: Call) -> Result<Reply> {
        let mut proc = self.io.lock().unwrap_or_else(|e| e.into_inner());
        call.id = proc.next;
        proc.next = proc.next.wrapping_add(1);
        let op = call.op.clone();
        let bytes = serde_json::to_vec(&call).map_err(|err| Error {
            kind: ErrorKind::Internal,
            message: err.to_string(),
        })?;
        if let Err(err) = write_frame(&mut proc.stdin, &bytes) {
            return Err(proc.closed(&op, err));
        }
        let raw = match read_frame(&mut proc.stdout) {
            Ok(raw) => raw,
            Err(err) => return Err(proc.closed(&op, err)),
        };
        let reply: Reply = serde_json::from_slice(&raw).map_err(|err| Error {
            kind: ErrorKind::Internal,
            message: format!("{op}: {err}"),
        })?;
        if reply.id != call.id {
            return Err(Error {
                kind: ErrorKind::Internal,
                message: format!("{op}: reply id {} != {}", reply.id, call.id),
            });
        }
        if !reply.ok {
            return Err(Error {
                kind: ErrorKind::Internal,
                message: if reply.error.is_empty() {
                    format!("{op} failed")
                } else {
                    reply.error
                },
            });
        }
        Ok(reply)
    }
}

struct Proc {
    child: Child,
    stdin: ChildStdin,
    stdout: BufReader<std::process::ChildStdout>,
    next: u64,
    reexec: bool,
}

impl Proc {
    fn closed(&mut self, op: &str, err: std::io::Error) -> Error {
        let status = self
            .child
            .try_wait()
            .ok()
            .flatten()
            .map(|s| format!(" exit={s}"))
            .unwrap_or_default();
        let hint = if self.reexec {
            " Call wisp::enter_worker() at the start of main, or set WISP_WORKER_BIN."
        } else {
            ""
        };
        Error {
            kind: ErrorKind::Internal,
            message: format!("{op}: worker closed ({err}{status}).{hint}"),
        }
    }
}

impl Drop for Proc {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn spawn_proc(name: &str, opts: &BusinessOpts) -> Result<Proc> {
    let (path, reexec) = worker_bin()?;
    let mut cmd = Command::new(&path);
    cmd.stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit())
        .env("WISP_BUSINESS", name)
        .env("WISP_PROTOCOL", if opts.protocol { "1" } else { "0" })
        .env(
            "LIGHTPANDA_V8_MAX_HEAP_MB",
            if opts.protocol { "64" } else { "256" },
        )
        .env(
            "WISP_V8_MAX_HEAP_MB",
            if opts.protocol { "64" } else { "256" },
        );
    if opts.protocol {
        cmd.env("LIGHTPANDA_HTTP_CACHE_ENTRIES", "16")
            .env("LIGHTPANDA_HTTP_MAX_CONCURRENT", "16")
            .env("LIGHTPANDA_LOAD_RESOURCES", "none");
    }
    if reexec {
        cmd.env("WISP_WORKER", "1");
        if path.to_string_lossy().contains("deps") {
            cmd.arg("--exact").arg("__wisp_worker_skip__");
        }
    } else {
        cmd.env_remove("WISP_WORKER");
    }
    let mut child = cmd.spawn().map_err(|err| Error {
        kind: ErrorKind::Internal,
        message: format!("spawn {}: {err}", path.display()),
    })?;
    let stdin = child.stdin.take().ok_or_else(|| Error {
        kind: ErrorKind::Internal,
        message: "worker stdin missing".into(),
    })?;
    let stdout = child.stdout.take().ok_or_else(|| Error {
        kind: ErrorKind::Internal,
        message: "worker stdout missing".into(),
    })?;
    let mut proc = Proc {
        child,
        stdin,
        stdout: BufReader::new(stdout),
        next: 1,
        reexec,
    };
    let raw = match read_frame(&mut proc.stdout) {
        Ok(raw) => raw,
        Err(err) => return Err(proc.closed("ready", err)),
    };
    let reply: Reply = serde_json::from_slice(&raw).map_err(|err| Error {
        kind: ErrorKind::Internal,
        message: format!("ready: {err}"),
    })?;
    if !reply.ok {
        return Err(Error {
            kind: ErrorKind::Internal,
            message: if reply.error.is_empty() {
                "worker failed to start".into()
            } else {
                reply.error
            },
        });
    }
    Ok(proc)
}

fn worker_bin() -> Result<(PathBuf, bool)> {
    if let Some(p) = std::env::var_os("WISP_WORKER_BIN") {
        return Ok((PathBuf::from(p), false));
    }
    if let Some(p) = std::env::var_os("CARGO_BIN_EXE_wisp_worker") {
        let path = PathBuf::from(p);
        if path.is_file() {
            return Ok((path, false));
        }
    }
    let exe = std::env::current_exe().map_err(|err| Error {
        kind: ErrorKind::Internal,
        message: err.to_string(),
    })?;
    let name = if cfg!(windows) {
        "wisp-worker.exe"
    } else {
        "wisp-worker"
    };
    if let Some(dir) = exe.parent() {
        let sibling = dir.join(name);
        if sibling.is_file() {
            return Ok((sibling, false));
        }
        let above = dir.join("..").join(name);
        if above.is_file() {
            return Ok((above, false));
        }
    }
    Ok((exe, true))
}

fn dispatch(browser: &mut Browser, call: Call) -> Reply {
    match dispatch_inner(browser, &call) {
        Ok(reply) => reply,
        Err(err) => Reply::fail(call.id, err.to_string()),
    }
}

fn dispatch_inner(browser: &mut Browser, call: &Call) -> Result<Reply> {
    match call.op.as_str() {
        "fingerprint" => {
            browser.set_fingerprint_json(&call.fingerprint)?;
            Ok(Reply::bare_ok(call.id))
        }
        "user_agent" => {
            browser.set_user_agent(&call.value)?;
            Ok(Reply::bare_ok(call.id))
        }
        "proxy" => {
            let proxy = if call.value.is_empty() {
                None
            } else {
                Some(call.value.as_str())
            };
            browser.set_proxy(proxy)?;
            Ok(Reply::bare_ok(call.id))
        }
        "header" => {
            browser.set_extra_header(&call.name, &call.value)?;
            Ok(Reply::bare_ok(call.id))
        }
        "req" => {
            let mut req = browser.req(&call.method, &call.url);
            for (k, v) in &call.headers {
                req = req.header(k, v);
            }
            if !call.body_b64.is_empty() {
                req = req.bytes(decode_b64(&call.body_b64)?);
            }
            let res = req.send()?;
            Ok(Reply {
                id: call.id,
                ok: true,
                flag: res.ok,
                status: res.status,
                url: res.url,
                body_b64: b64_std(&res.body),
                headers: res.headers.items,
                ..Reply::default()
            })
        }
        "open" => {
            browser.open(&call.url)?;
            Ok(Reply::bare_ok(call.id))
        }
        "eval" => Ok(Reply::text(call.id, browser.eval(&call.script)?)),
        "eval_json" => Ok(Reply::text(call.id, browser.eval_json(&call.script)?)),
        "cookies" => Ok(Reply::text(call.id, browser.cookies()?)),
        "add_cookies" => {
            browser.add_cookies(&call.domain, call.cookies.clone())?;
            Ok(Reply::bare_ok(call.id))
        }
        "replace_cookies" => {
            browser.replace_cookies(&call.domain, call.cookies.clone())?;
            Ok(Reply::bare_ok(call.id))
        }
        "ensure_origin_html" => {
            let flag = browser.ensure_origin_html(&call.url, &call.html)?;
            Ok(Reply {
                id: call.id,
                ok: true,
                flag,
                ..Reply::default()
            })
        }
        "gc" => {
            browser.gc()?;
            Ok(Reply::bare_ok(call.id))
        }
        other => Err(Error {
            kind: ErrorKind::Invalid,
            message: format!("unknown op {other}"),
        }),
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
struct Call {
    id: u64,
    op: String,
    #[serde(default)]
    url: String,
    #[serde(default)]
    method: String,
    #[serde(default)]
    body_b64: String,
    #[serde(default)]
    script: String,
    #[serde(default)]
    domain: String,
    #[serde(default)]
    html: String,
    #[serde(default)]
    fingerprint: String,
    #[serde(default)]
    name: String,
    #[serde(default)]
    value: String,
    #[serde(default)]
    cookies: serde_json::Value,
    #[serde(default)]
    headers: Vec<(String, String)>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
struct Reply {
    id: u64,
    ok: bool,
    #[serde(default)]
    error: String,
    #[serde(default)]
    flag: bool,
    #[serde(default)]
    status: u16,
    #[serde(default)]
    url: String,
    #[serde(default)]
    text: String,
    #[serde(default)]
    body_b64: String,
    #[serde(default)]
    headers: Vec<(String, String)>,
}

impl Reply {
    fn ready() -> Self {
        Self {
            id: 0,
            ok: true,
            text: "ready".into(),
            ..Self::default()
        }
    }

    fn bare_ok(id: u64) -> Self {
        Self {
            id,
            ok: true,
            ..Self::default()
        }
    }

    fn text(id: u64, text: String) -> Self {
        Self {
            id,
            ok: true,
            text,
            ..Self::default()
        }
    }

    fn fail(id: u64, error: String) -> Self {
        Self {
            id,
            ok: false,
            error,
            ..Self::default()
        }
    }
}

fn write_reply(w: &mut impl Write, reply: &Reply) -> Result<()> {
    let bytes = serde_json::to_vec(reply).map_err(|err| Error {
        kind: ErrorKind::Internal,
        message: err.to_string(),
    })?;
    if bytes.len() > MAX_FRAME {
        let small = Reply::fail(reply.id, "response exceeds 16MB".into());
        let bytes = serde_json::to_vec(&small).map_err(|err| Error {
            kind: ErrorKind::Internal,
            message: err.to_string(),
        })?;
        write_frame(w, &bytes).map_err(|err| Error {
            kind: ErrorKind::Internal,
            message: err.to_string(),
        })?;
        return Ok(());
    }
    write_frame(w, &bytes).map_err(|err| Error {
        kind: ErrorKind::Internal,
        message: err.to_string(),
    })?;
    Ok(())
}

fn write_frame(w: &mut impl Write, payload: &[u8]) -> std::io::Result<()> {
    if payload.len() > MAX_FRAME {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            "frame too large",
        ));
    }
    w.write_all(&(payload.len() as u32).to_le_bytes())?;
    w.write_all(payload)?;
    w.flush()?;
    Ok(())
}

fn read_frame(r: &mut impl Read) -> std::io::Result<Vec<u8>> {
    let mut lenb = [0u8; 4];
    r.read_exact(&mut lenb)?;
    let n = u32::from_le_bytes(lenb) as usize;
    if n > MAX_FRAME {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            "frame too large",
        ));
    }
    let mut buf = vec![0u8; n];
    r.read_exact(&mut buf)?;
    Ok(buf)
}

fn decode_b64(s: &str) -> Result<Vec<u8>> {
    if s.is_empty() {
        return Ok(Vec::new());
    }
    fn val(c: u8) -> std::result::Result<u8, ()> {
        match c {
            b'A'..=b'Z' => Ok(c - b'A'),
            b'a'..=b'z' => Ok(c - b'a' + 26),
            b'0'..=b'9' => Ok(c - b'0' + 52),
            b'+' => Ok(62),
            b'/' => Ok(63),
            _ => Err(()),
        }
    }
    let bytes = s.as_bytes();
    if bytes.len() % 4 != 0 {
        return Err(Error {
            kind: ErrorKind::Invalid,
            message: "bad base64".into(),
        });
    }
    let mut out = Vec::with_capacity(bytes.len() / 4 * 3);
    let mut i = 0;
    while i < bytes.len() {
        let (a, b, c, d) = (bytes[i], bytes[i + 1], bytes[i + 2], bytes[i + 3]);
        let (av, bv) = match (val(a), val(b)) {
            (Ok(av), Ok(bv)) => (av, bv),
            _ => {
                return Err(Error {
                    kind: ErrorKind::Invalid,
                    message: "bad base64".into(),
                })
            }
        };
        out.push((av << 2) | (bv >> 4));
        if c != b'=' {
            let cv = val(c).map_err(|_| Error {
                kind: ErrorKind::Invalid,
                message: "bad base64".into(),
            })?;
            out.push((bv << 4) | (cv >> 2));
            if d != b'=' {
                let dv = val(d).map_err(|_| Error {
                    kind: ErrorKind::Invalid,
                    message: "bad base64".into(),
                })?;
                out.push((cv << 6) | dv);
            }
        }
        i += 4;
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frame_roundtrip() {
        let call = Call {
            id: 3,
            op: "get".into(),
            url: "https://example.com".into(),
            ..Call::default()
        };
        let bytes = serde_json::to_vec(&call).unwrap();
        let mut buf = Vec::new();
        write_frame(&mut buf, &bytes).unwrap();
        let got = read_frame(&mut &buf[..]).unwrap();
        let back: Call = serde_json::from_slice(&got).unwrap();
        assert_eq!(back.id, 3);
        assert_eq!(back.url, "https://example.com");
        assert_eq!(decode_b64(&b64_std(b"hi")).unwrap(), b"hi");
        assert_eq!(decode_b64("").unwrap(), b"");
    }

    #[test]
    fn frame_rejects_huge_len() {
        let buf = u32::MAX.to_le_bytes();
        let err = read_frame(&mut &buf[..]).unwrap_err();
        assert_eq!(err.kind(), std::io::ErrorKind::InvalidData);
    }

    #[test]
    fn empty_business_name_is_rejected() {
        match Fleet::new().business("", BusinessOpts::default()) {
            Err(err) => assert_eq!(err.kind, ErrorKind::Invalid),
            Ok(_) => panic!("empty name started"),
        }
    }
}
