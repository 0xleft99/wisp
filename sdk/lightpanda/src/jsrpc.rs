//! Call a function by group and action over HTTP, HTTPS, WebSocket, or WSS.
//!
//! One plain listener speaks HTTP and WebSocket. Pass a certificate and the
//! same listener speaks HTTPS and WSS. A caller picks the transport with the
//! URL scheme. A Rust closure handles the action on the spot. A function that
//! lives in the page is run on the browser thread inside [`crate::Browser::pump`].
//!
//! ```ignore
//! let rpc = wisp::JsRpc::bind("127.0.0.1:12080")?;
//! rpc.handle("demo", "echo", |param| Ok(param))?;
//! let value = wisp::jsrpc::call(&rpc.url("http"), "demo", "echo", &serde_json::json!(1))?;
//! let value = wisp::jsrpc::call(&rpc.url("ws"), "demo", "echo", &serde_json::json!(1))?;
//! ```

use std::collections::HashMap;
use std::io::{self, Read, Write};
use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpListener, TcpStream, ToSocketAddrs};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use base64::Engine;
use serde_json::{json, Value};
use sha1::{Digest, Sha1};

use crate::{Error, ErrorKind, Result};

const WS_GUID: &str = "258EAFA5-E914-47DA-95CA-C5AB0DC85B11";
const MAX_BODY: usize = 1024 * 1024;

fn fail(message: impl Into<String>) -> Error {
    Error {
        kind: ErrorKind::Invalid,
        message: message.into(),
    }
}

fn timed_out(message: impl Into<String>) -> Error {
    Error {
        kind: ErrorKind::Timeout,
        message: message.into(),
    }
}

fn crypto() {
    let _ = rustls::crypto::ring::default_provider().install_default();
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Scheme {
    Http,
    Https,
    Ws,
    Wss,
}

impl Scheme {
    fn tls(self) -> bool {
        matches!(self, Scheme::Https | Scheme::Wss)
    }

    fn ws(self) -> bool {
        matches!(self, Scheme::Ws | Scheme::Wss)
    }
}

struct Remote {
    scheme: Scheme,
    host: String,
    port: u16,
    path: String,
    group: String,
}

fn parse_remote(url: &str) -> Result<Remote> {
    let (scheme, rest) = if let Some(rest) = url.strip_prefix("https://") {
        (Scheme::Https, rest)
    } else if let Some(rest) = url.strip_prefix("http://") {
        (Scheme::Http, rest)
    } else if let Some(rest) = url.strip_prefix("wss://") {
        (Scheme::Wss, rest)
    } else if let Some(rest) = url.strip_prefix("ws://") {
        (Scheme::Ws, rest)
    } else {
        return Err(fail("jsrpc url needs http, https, ws, or wss"));
    };
    let (hostport, pathq) = match rest.find('/') {
        Some(i) => (&rest[..i], &rest[i..]),
        None => (rest, ""),
    };
    if hostport.is_empty() {
        return Err(fail("jsrpc url has no host"));
    }
    let (host, port) = if let Some(host) = hostport.strip_prefix('[') {
        let end = host.find(']').ok_or_else(|| fail("bad jsrpc host"))?;
        let host_name = &host[..end];
        let after = &host[end + 1..];
        let port = if let Some(p) = after.strip_prefix(':') {
            p.parse::<u16>().map_err(|_| fail("bad jsrpc port"))?
        } else if scheme.tls() {
            443
        } else {
            80
        };
        (host_name.to_string(), port)
    } else if let Some((host, port)) = hostport.rsplit_once(':') {
        if host.contains(':') {
            return Err(fail("bad jsrpc host"));
        }
        let port = port.parse::<u16>().map_err(|_| fail("bad jsrpc port"))?;
        (host.to_string(), port)
    } else {
        let port = if scheme.tls() { 443 } else { 80 };
        (hostport.to_string(), port)
    };
    let (path, query) = match pathq.split_once('?') {
        Some((path, query)) => (path, query),
        None => (pathq, ""),
    };
    let path = if path.is_empty() {
        if scheme.ws() {
            "/ws".to_string()
        } else {
            "/go".to_string()
        }
    } else {
        path.to_string()
    };
    let group = query_map(query).get("group").cloned().unwrap_or_default();
    Ok(Remote {
        scheme,
        host,
        port,
        path,
        group,
    })
}

fn query_map(query: &str) -> HashMap<String, String> {
    let mut out = HashMap::new();
    if query.is_empty() {
        return out;
    }
    for part in query.split('&') {
        if part.is_empty() {
            continue;
        }
        let (key, value) = part.split_once('=').unwrap_or((part, ""));
        out.insert(decode_query(key), decode_query(value));
    }
    out
}

fn encode_query(text: &str) -> String {
    let mut out = String::new();
    for byte in text.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(byte as char);
            }
            _ => out.push_str(&format!("%{byte:02X}")),
        }
    }
    out
}

fn decode_query(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'+' => {
                out.push(b' ');
                i += 1;
            }
            b'%' if i + 2 < bytes.len() => {
                let hex = &text[i + 1..i + 3];
                if let Ok(byte) = u8::from_str_radix(hex, 16) {
                    out.push(byte);
                    i += 3;
                } else {
                    out.push(bytes[i]);
                    i += 1;
                }
            }
            byte => {
                out.push(byte);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn parse_param(raw: &str) -> Value {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Value::Null;
    }
    serde_json::from_str(trimmed).unwrap_or_else(|_| Value::String(raw.to_string()))
}

fn next_id() -> String {
    static N: AtomicU64 = AtomicU64::new(1);
    N.fetch_add(1, Ordering::Relaxed).to_string()
}

type Handler = Arc<dyn Fn(Value) -> std::result::Result<Value, String> + Send + Sync>;

struct WorkerMsg {
    action: String,
    param: Value,
    id: String,
    reply: Sender<std::result::Result<Value, String>>,
}

struct Inner {
    shutdown: AtomicBool,
    wake: SocketAddr,
    tls: bool,
    advertise: String,
    port: u16,
    handlers: Mutex<HashMap<(String, String), Handler>>,
    pages: Mutex<std::collections::HashSet<(String, String)>>,
    workers: Mutex<HashMap<String, (u64, Sender<WorkerMsg>)>>,
    page_tx: Sender<PageCall>,
    page_rx: Mutex<Receiver<PageCall>>,
    worker_ids: AtomicU64,
}

impl Inner {
    fn shut(&self) {
        self.shutdown.store(true, Ordering::SeqCst);
        let _ = TcpStream::connect_timeout(&self.wake, Duration::from_millis(300));
    }

    fn stopped(&self) -> bool {
        self.shutdown.load(Ordering::Relaxed)
    }
}

/// One action the page should run. [`crate::Browser::pump`] finishes it.
pub(crate) struct PageCall {
    pub group: String,
    pub action: String,
    pub param: Value,
    reply: Sender<std::result::Result<Value, String>>,
}

impl PageCall {
    pub(crate) fn finish(self, result: std::result::Result<Value, String>) {
        let _ = self.reply.send(result);
    }
}

/// A jsrpc listener. Plain sockets serve HTTP and WebSocket. With a
/// certificate the same port serves HTTPS and WSS.
pub struct JsRpc {
    inner: Arc<Inner>,
    owner: bool,
}

impl Clone for JsRpc {
    fn clone(&self) -> Self {
        Self {
            inner: Arc::clone(&self.inner),
            owner: false,
        }
    }
}

impl Drop for JsRpc {
    fn drop(&mut self) {
        if self.owner {
            self.inner.shut();
        }
    }
}

impl JsRpc {
    /// Listen for `http://` and `ws://` calls.
    pub fn bind(addr: impl AsRef<str>) -> Result<Self> {
        Self::start(addr.as_ref(), None)
    }

    /// Listen for `https://` and `wss://` calls. `cert_pem` and `key_pem` are PEM text.
    pub fn bind_tls(addr: impl AsRef<str>, cert_pem: &str, key_pem: &str) -> Result<Self> {
        crypto();
        let config = server_config(cert_pem, key_pem)?;
        Self::start(addr.as_ref(), Some(config))
    }

    fn start(addr: &str, tls: Option<Arc<rustls::ServerConfig>>) -> Result<Self> {
        let listener = TcpListener::bind(addr).map_err(|err| fail(format!("jsrpc bind: {err}")))?;
        let local = listener
            .local_addr()
            .map_err(|err| fail(format!("jsrpc bind: {err}")))?;
        let advertise = advertise_host(addr);
        let wake = if local.ip().is_unspecified() {
            SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), local.port())
        } else {
            local
        };
        let (page_tx, page_rx) = mpsc::channel();
        let inner = Arc::new(Inner {
            shutdown: AtomicBool::new(false),
            wake,
            tls: tls.is_some(),
            advertise,
            port: local.port(),
            handlers: Mutex::new(HashMap::new()),
            pages: Mutex::new(std::collections::HashSet::new()),
            workers: Mutex::new(HashMap::new()),
            page_tx,
            page_rx: Mutex::new(page_rx),
            worker_ids: AtomicU64::new(1),
        });
        let accept = Arc::clone(&inner);
        thread::spawn(move || accept_loop(listener, tls, accept));
        Ok(Self { inner, owner: true })
    }

    pub fn port(&self) -> u16 {
        self.inner.port
    }

    pub fn tls(&self) -> bool {
        self.inner.tls
    }

    /// `http`, `https`, `ws`, or `wss`. HTTP URLs end in `/go`. WebSocket URLs end in `/ws`.
    pub fn url(&self, scheme: &str) -> String {
        let scheme = scheme.trim().trim_end_matches("://");
        let host = match scheme {
            "https" | "wss"
                if self.inner.advertise == "127.0.0.1" || self.inner.advertise == "localhost" =>
            {
                "localhost".to_string()
            }
            _ => self.inner.advertise.clone(),
        };
        let path = if scheme == "ws" || scheme == "wss" {
            "/ws"
        } else {
            "/go"
        };
        format!("{scheme}://{host}:{}{path}", self.inner.port)
    }

    /// Handle `group` / `action` on the calling thread. `param` is the JSON argument.
    pub fn handle<F>(&self, group: impl Into<String>, action: impl Into<String>, f: F)
    where
        F: Fn(Value) -> std::result::Result<Value, String> + Send + Sync + 'static,
    {
        let mut map = self
            .inner
            .handlers
            .lock()
            .unwrap_or_else(|err| err.into_inner());
        map.insert((group.into(), action.into()), Arc::new(f));
    }

    /// The action runs in the page the next time that browser pumps.
    pub fn page_action(&self, group: impl Into<String>, action: impl Into<String>) {
        let mut set = self
            .inner
            .pages
            .lock()
            .unwrap_or_else(|err| err.into_inner());
        set.insert((group.into(), action.into()));
    }

    pub(crate) fn poll_page(&self) -> Option<PageCall> {
        let rx = self.inner.page_rx.lock().ok()?;
        rx.try_recv().ok()
    }
}

fn advertise_host(addr: &str) -> String {
    let host = addr
        .rsplit_once(':')
        .map(|(host, _)| host)
        .unwrap_or(addr)
        .trim_matches(['[', ']']);
    if host.is_empty() || host == "0.0.0.0" || host == "::" {
        "127.0.0.1".to_string()
    } else {
        host.to_string()
    }
}

fn accept_loop(listener: TcpListener, tls: Option<Arc<rustls::ServerConfig>>, inner: Arc<Inner>) {
    while !inner.stopped() {
        match listener.accept() {
            Ok((sock, _)) => {
                if inner.stopped() {
                    break;
                }
                let inner = Arc::clone(&inner);
                let tls = tls.clone();
                thread::spawn(move || {
                    let _ = sock.set_nodelay(true);
                    let _ = serve_socket(sock, tls, inner);
                });
            }
            Err(_) => break,
        }
    }
}

fn serve_socket(
    sock: TcpStream,
    tls: Option<Arc<rustls::ServerConfig>>,
    inner: Arc<Inner>,
) -> Result<()> {
    let _ = sock.set_read_timeout(Some(Duration::from_secs(30)));
    let _ = sock.set_write_timeout(Some(Duration::from_secs(30)));
    if let Some(config) = tls {
        crypto();
        let conn = rustls::ServerConnection::new(config).map_err(|err| fail(err.to_string()))?;
        let io = rustls::StreamOwned::new(conn, sock);
        serve_conn(Conn::new(io), inner)
    } else {
        serve_conn(Conn::new(sock), inner)
    }
}

fn serve_conn<S: Read + Write + IoTimeout>(mut conn: Conn<S>, inner: Arc<Inner>) -> Result<()> {
    let (head, headers, _) = read_http_head(&mut conn)?;
    let mut parts = head.split_whitespace();
    let _method = parts.next().unwrap_or("");
    let target = parts.next().unwrap_or("/");
    let (_path, query) = target.split_once('?').unwrap_or((target, ""));
    let query = query_map(query);
    let upgrade = headers
        .get("upgrade")
        .map(|v| v.eq_ignore_ascii_case("websocket"))
        .unwrap_or(false);
    if upgrade {
        handshake_server(&mut conn, &headers)?;
        let group = query
            .get("group")
            .cloned()
            .unwrap_or_else(|| "default".into());
        let worker = query
            .get("worker")
            .map(|v| v == "1" || v == "true")
            .unwrap_or(false);
        if worker {
            worker_loop(conn, inner, group);
        } else {
            caller_loop(conn, inner, group);
        }
        return Ok(());
    }
    let body = read_body(&mut conn, &headers)?;
    let (group, action, param) = http_args(&query, &body)?;
    let result = dispatch(&inner, &group, &action, param);
    match result {
        Ok(value) => {
            write_http(
                &mut conn,
                200,
                &serde_json::to_vec(&value).unwrap_or_else(|_| b"null".to_vec()),
            )?;
        }
        Err(message) => {
            let status = if message.starts_with("missing") {
                404
            } else {
                500
            };
            let body = serde_json::to_vec(&json!({"error": message})).unwrap_or_default();
            write_http(&mut conn, status, &body)?;
        }
    }
    Ok(())
}

fn http_args(query: &HashMap<String, String>, body: &[u8]) -> Result<(String, String, Value)> {
    if !body.is_empty() {
        if let Ok(value) = serde_json::from_slice::<Value>(body) {
            let group = value
                .get("group")
                .and_then(|v| v.as_str())
                .unwrap_or("default")
                .to_string();
            let action = value
                .get("action")
                .or_else(|| value.get("name"))
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            if action.is_empty() {
                return Err(fail("jsrpc action is empty"));
            }
            let param = value.get("param").cloned().unwrap_or(Value::Null);
            return Ok((group, action, param));
        }
    }
    let group = query
        .get("group")
        .cloned()
        .filter(|g| !g.is_empty())
        .unwrap_or_else(|| "default".into());
    let action = query
        .get("action")
        .or_else(|| query.get("name"))
        .cloned()
        .unwrap_or_default();
    if action.is_empty() {
        return Err(fail("jsrpc action is empty"));
    }
    let param = query
        .get("param")
        .map(|raw| parse_param(raw))
        .unwrap_or(Value::Null);
    Ok((group, action, param))
}

fn dispatch(
    inner: &Inner,
    group: &str,
    action: &str,
    param: Value,
) -> std::result::Result<Value, String> {
    let key = (group.to_string(), action.to_string());
    let handler = {
        let map = inner.handlers.lock().unwrap_or_else(|err| err.into_inner());
        map.get(&key).cloned()
    };
    if let Some(handler) = handler {
        return handler(param);
    }
    let on_page = {
        let pages = inner.pages.lock().unwrap_or_else(|err| err.into_inner());
        pages.contains(&key)
    };
    if on_page {
        let (tx, rx) = mpsc::channel();
        inner
            .page_tx
            .send(PageCall {
                group: group.to_string(),
                action: action.to_string(),
                param,
                reply: tx,
            })
            .map_err(|_| "page closed".to_string())?;
        return rx
            .recv_timeout(Duration::from_secs(20))
            .map_err(|_| "page action timed out".to_string())?;
    }
    let worker = {
        let map = inner.workers.lock().unwrap_or_else(|err| err.into_inner());
        map.get(group).map(|(_, tx)| tx.clone())
    };
    if let Some(worker) = worker {
        let id = next_id();
        let (tx, rx) = mpsc::channel();
        worker
            .send(WorkerMsg {
                action: action.to_string(),
                param,
                id,
                reply: tx,
            })
            .map_err(|_| "worker closed".to_string())?;
        return rx
            .recv_timeout(Duration::from_secs(20))
            .map_err(|_| "worker timed out".to_string())?;
    }
    Err(format!("missing {group}/{action}"))
}

fn caller_loop<S: Read + Write + IoTimeout>(
    mut conn: Conn<S>,
    inner: Arc<Inner>,
    default_group: String,
) {
    let _ = conn.io.set_read_timeout(Some(Duration::from_millis(200)));
    while !inner.stopped() {
        let text = match read_text(&mut conn) {
            Ok(text) => text,
            Err(err) if idle(&err) => continue,
            Err(_) => break,
        };
        let msg: Value = match serde_json::from_str(&text) {
            Ok(value) => value,
            Err(_) => continue,
        };
        if is_worker_hello(&msg) {
            let group = msg
                .get("group")
                .and_then(|v| v.as_str())
                .unwrap_or(default_group.as_str())
                .to_string();
            worker_loop(conn, inner, group);
            return;
        }
        let action = msg.get("action").and_then(|v| v.as_str()).unwrap_or("");
        if action.is_empty() {
            continue;
        }
        let group = msg
            .get("group")
            .and_then(|v| v.as_str())
            .filter(|g| !g.is_empty())
            .unwrap_or(default_group.as_str())
            .to_string();
        let id = message_id(&msg).unwrap_or_else(next_id);
        let param = msg.get("param").cloned().unwrap_or(Value::Null);
        let result = dispatch(&inner, &group, action, param);
        let frame = match result {
            Ok(data) => {
                json!({"group": group, "action": action, "id": id, "_id": id, "data": data})
            }
            Err(error) => {
                json!({"group": group, "action": action, "id": id, "_id": id, "error": error})
            }
        };
        if write_text(&mut conn, &frame, false).is_err() {
            break;
        }
    }
}

fn is_worker_hello(msg: &Value) -> bool {
    msg.get("worker").and_then(|v| v.as_bool()) == Some(true)
        || (msg.get("register").is_some() && msg.get("action").is_none())
}

fn worker_loop<S: Read + Write + IoTimeout>(mut conn: Conn<S>, inner: Arc<Inner>, group: String) {
    let (tx, rx) = mpsc::channel();
    let id = inner.worker_ids.fetch_add(1, Ordering::Relaxed);
    {
        let mut map = inner.workers.lock().unwrap_or_else(|err| err.into_inner());
        map.insert(group.clone(), (id, tx));
    }
    let _ = write_text(&mut conn, &json!({"ok": true, "group": group}), false);
    let _ = conn.io.set_read_timeout(Some(Duration::from_millis(200)));
    let mut pending: HashMap<String, Sender<std::result::Result<Value, String>>> = HashMap::new();
    while !inner.stopped() {
        while let Ok(msg) = rx.try_recv() {
            let frame = json!({
                "action": msg.action,
                "param": msg.param,
                "id": msg.id,
                "_id": msg.id,
            });
            if write_text(&mut conn, &frame, false).is_err() {
                let _ = msg.reply.send(Err("worker closed".into()));
                break;
            }
            pending.insert(msg.id, msg.reply);
        }
        let text = match read_text(&mut conn) {
            Ok(text) => text,
            Err(err) if idle(&err) => continue,
            Err(_) => break,
        };
        let Ok(msg) = serde_json::from_str::<Value>(&text) else {
            continue;
        };
        if let Some(id) = message_id(&msg) {
            if let Some(reply) = pending.remove(&id) {
                let result = if let Some(error) = msg.get("error").and_then(|v| v.as_str()) {
                    Err(error.to_string())
                } else if let Some(data) = msg.get("data") {
                    Ok(data.clone())
                } else if let Some(message) = msg.get("message") {
                    Ok(message.clone())
                } else {
                    Err("worker reply is empty".into())
                };
                let _ = reply.send(result);
                continue;
            }
        }
    }
    let mut map = inner.workers.lock().unwrap_or_else(|err| err.into_inner());
    if map.get(&group).is_some_and(|(cur, _)| *cur == id) {
        map.remove(&group);
    }
}

fn message_id(msg: &Value) -> Option<String> {
    msg.get("id")
        .or_else(|| msg.get("_id"))
        .and_then(|v| {
            v.as_str()
                .map(str::to_string)
                .or_else(|| v.as_u64().map(|n| n.to_string()))
        })
        .filter(|id| !id.is_empty())
}

fn idle(err: &io::Error) -> bool {
    matches!(
        err.kind(),
        io::ErrorKind::TimedOut | io::ErrorKind::WouldBlock
    )
}

/// Caller. The URL scheme selects HTTP, HTTPS, WebSocket, or WSS.
pub struct Endpoint {
    remote: Remote,
    trust_pem: Option<String>,
    timeout: Duration,
}

impl Endpoint {
    pub fn open(url: impl AsRef<str>) -> Result<Self> {
        Ok(Self {
            remote: parse_remote(url.as_ref())?,
            trust_pem: None,
            timeout: Duration::from_secs(20),
        })
    }

    /// Trust this PEM certificate instead of the public roots. Used for a server
    /// started with [`JsRpc::bind_tls`].
    pub fn trust_pem(mut self, pem: impl Into<String>) -> Self {
        self.trust_pem = Some(pem.into());
        self
    }

    pub fn timeout(mut self, timeout: Duration) -> Self {
        self.timeout = timeout;
        self
    }

    pub fn call(&self, group: &str, action: &str, param: &Value) -> Result<Value> {
        let group = if group.is_empty() {
            if self.remote.group.is_empty() {
                "default"
            } else {
                self.remote.group.as_str()
            }
        } else {
            group
        };
        if action.is_empty() {
            return Err(fail("jsrpc action is empty"));
        }
        if self.remote.scheme.ws() {
            self.call_ws(group, action, param)
        } else {
            self.call_http(group, action, param)
        }
    }

    /// Stay on the socket and answer actions for `group`. Returns when the socket closes.
    pub fn worker<F>(&self, group: &str, handler: F) -> Result<()>
    where
        F: Fn(&str, Value) -> std::result::Result<Value, String>,
    {
        if !self.remote.scheme.ws() {
            return Err(fail("jsrpc worker needs a ws or wss url"));
        }
        let mut conn = dial(
            &self.remote,
            self.trust_pem.as_deref(),
            self.timeout,
            true,
            group,
        )?;
        let first = read_text(&mut conn).map_err(|err| fail(format!("websocket: {err}")))?;
        if !is_ack(&serde_json::from_str(&first).unwrap_or(Value::Null)) {
            answer_one(&mut conn, &first, &handler)?;
        }
        loop {
            let text = read_text(&mut conn).map_err(|err| fail(format!("websocket: {err}")))?;
            answer_one(&mut conn, &text, &handler)?;
        }
    }

    fn call_http(&self, group: &str, action: &str, param: &Value) -> Result<Value> {
        let mut conn = dial(
            &self.remote,
            self.trust_pem.as_deref(),
            self.timeout,
            false,
            group,
        )?;
        let param_text = match param {
            Value::String(text) => text.clone(),
            other => other.to_string(),
        };
        let path = format!(
            "{}?group={}&action={}&param={}",
            self.remote.path,
            encode_query(group),
            encode_query(action),
            encode_query(&param_text)
        );
        let req = format!(
            "GET {path} HTTP/1.1\r\nHost: {}\r\nConnection: close\r\nAccept: application/json\r\n\r\n",
            self.remote.host
        );
        conn.io
            .write_all(req.as_bytes())
            .map_err(|err| fail(format!("jsrpc http: {err}")))?;
        let (head, headers, _) = read_http_head(&mut conn)?;
        let status = head
            .split_whitespace()
            .nth(1)
            .and_then(|s| s.parse::<u16>().ok())
            .unwrap_or(0);
        let body = read_body(&mut conn, &headers).unwrap_or_default();
        if status >= 400 {
            let message = serde_json::from_slice::<Value>(&body)
                .ok()
                .and_then(|v| v.get("error").and_then(|e| e.as_str()).map(str::to_string))
                .unwrap_or_else(|| String::from_utf8_lossy(&body).chars().take(180).collect());
            return Err(fail(if message.is_empty() {
                format!("jsrpc http {status}")
            } else {
                message
            }));
        }
        Ok(parse_param(&String::from_utf8_lossy(&body)))
    }

    fn call_ws(&self, group: &str, action: &str, param: &Value) -> Result<Value> {
        let mut conn = dial(
            &self.remote,
            self.trust_pem.as_deref(),
            self.timeout,
            false,
            group,
        )?;
        let id = next_id();
        let frame = json!({
            "group": group,
            "action": action,
            "param": param,
            "id": id,
            "_id": id,
        });
        write_text(&mut conn, &frame, true)?;
        let started = std::time::Instant::now();
        loop {
            if started.elapsed() > self.timeout {
                return Err(timed_out("jsrpc websocket timed out"));
            }
            let text = read_text(&mut conn).map_err(|err| fail(format!("websocket: {err}")))?;
            let msg: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
            if message_id(&msg).as_deref() != Some(id.as_str()) && msg.get("action").is_some() {
                continue;
            }
            if let Some(error) = msg.get("error").and_then(|v| v.as_str()) {
                return Err(fail(error));
            }
            if let Some(data) = msg.get("data") {
                return Ok(data.clone());
            }
            if let Some(message) = msg.get("message") {
                return Ok(message.clone());
            }
            if msg.get("action").is_none() {
                return Ok(msg);
            }
        }
    }
}

fn is_ack(msg: &Value) -> bool {
    msg.get("ok").and_then(|v| v.as_bool()) == Some(true) && msg.get("action").is_none()
}

fn answer_one<S: Read + Write, F>(conn: &mut Conn<S>, text: &str, handler: &F) -> Result<()>
where
    F: Fn(&str, Value) -> std::result::Result<Value, String>,
{
    let msg: Value = serde_json::from_str(text).unwrap_or(Value::Null);
    if is_ack(&msg) {
        return Ok(());
    }
    let action = msg.get("action").and_then(|v| v.as_str()).unwrap_or("");
    if action.is_empty() {
        return Ok(());
    }
    let param = msg.get("param").cloned().unwrap_or(Value::Null);
    let id = message_id(&msg).unwrap_or_default();
    let frame = match handler(action, param) {
        Ok(data) => json!({"action": action, "id": id, "_id": id, "data": data, "message": data}),
        Err(error) => json!({"action": action, "id": id, "_id": id, "error": error}),
    };
    write_text(conn, &frame, true)
}

/// `GET /go?group&action&param`, or the same call over `ws`, `https`, or `wss`.
pub fn call(url: &str, group: &str, action: &str, param: &Value) -> Result<Value> {
    Endpoint::open(url)?.call(group, action, param)
}

pub(crate) fn define_action_script(group: &str, action: &str, function_js: &str) -> String {
    let group = serde_json::to_string(group).unwrap_or_else(|_| "\"\"".into());
    let action = serde_json::to_string(action).unwrap_or_else(|_| "\"\"".into());
    format!(
        "return (function(){{var g={group};var a={action};window.__wispRpc=window.__wispRpc||{{}};window.__wispRpc[g]=window.__wispRpc[g]||{{}};window.__wispRpc[g][a]={function_js};return true;}})()"
    )
}

pub(crate) fn run_action_script(group: &str, action: &str, param: &Value) -> String {
    let group = serde_json::to_string(group).unwrap_or_else(|_| "\"\"".into());
    let action = serde_json::to_string(action).unwrap_or_else(|_| "\"\"".into());
    let param = param.to_string();
    format!(
        "return (function(){{var fn=window.__wispRpc&&window.__wispRpc[{group}]&&window.__wispRpc[{group}][{action}];if(typeof fn!==\"function\")return {{ok:false,error:\"missing\"}};try{{var data=fn({param});return {{ok:true,data:data===undefined?null:data}};}}catch(e){{return {{ok:false,error:String(e&&e.message||e)}};}}}})()"
    )
}

pub(crate) fn page_result(value: &Value) -> std::result::Result<Value, String> {
    if value.get("ok").and_then(|v| v.as_bool()) == Some(true) {
        Ok(value.get("data").cloned().unwrap_or(Value::Null))
    } else {
        Err(value
            .get("error")
            .and_then(|v| v.as_str())
            .unwrap_or("page action failed")
            .to_string())
    }
}

trait IoTimeout {
    fn set_read_timeout(&mut self, timeout: Option<Duration>) -> io::Result<()>;
}

impl IoTimeout for TcpStream {
    fn set_read_timeout(&mut self, timeout: Option<Duration>) -> io::Result<()> {
        TcpStream::set_read_timeout(self, timeout)
    }
}

impl<T: Read + Write + IoTimeout> IoTimeout for rustls::StreamOwned<rustls::ServerConnection, T> {
    fn set_read_timeout(&mut self, timeout: Option<Duration>) -> io::Result<()> {
        self.sock.set_read_timeout(timeout)
    }
}

impl<T: Read + Write + IoTimeout> IoTimeout for rustls::StreamOwned<rustls::ClientConnection, T> {
    fn set_read_timeout(&mut self, timeout: Option<Duration>) -> io::Result<()> {
        self.sock.set_read_timeout(timeout)
    }
}

struct Conn<S> {
    io: S,
    buf: Vec<u8>,
}

impl<S> Conn<S> {
    fn new(io: S) -> Self {
        Self {
            io,
            buf: Vec::new(),
        }
    }
}

impl<S: Read> Conn<S> {
    fn pull(&mut self) -> io::Result<()> {
        let mut tmp = [0u8; 4096];
        let n = self.io.read(&mut tmp)?;
        if n == 0 {
            return Err(io::Error::new(io::ErrorKind::UnexpectedEof, "closed"));
        }
        self.buf.extend_from_slice(&tmp[..n]);
        Ok(())
    }

    fn take(&mut self, n: usize) -> io::Result<Vec<u8>> {
        while self.buf.len() < n {
            self.pull()?;
        }
        let out = self.buf[..n].to_vec();
        self.buf.drain(..n);
        Ok(out)
    }
}

fn read_http_head<S: Read>(
    conn: &mut Conn<S>,
) -> Result<(String, HashMap<String, String>, Vec<u8>)> {
    loop {
        if let Some(end) = find_sep(&conn.buf) {
            let raw = String::from_utf8_lossy(&conn.buf[..end]).into_owned();
            conn.buf.drain(..end + 4);
            let mut lines = raw.split("\r\n");
            let start = lines.next().unwrap_or("").to_string();
            let mut headers = HashMap::new();
            for line in lines {
                if let Some((name, value)) = line.split_once(':') {
                    headers.insert(name.trim().to_ascii_lowercase(), value.trim().to_string());
                }
            }
            return Ok((start, headers, Vec::new()));
        }
        if conn.buf.len() > 65_536 {
            return Err(fail("jsrpc headers are too large"));
        }
        conn.pull()
            .map_err(|err| fail(format!("jsrpc http: {err}")))?;
    }
}

fn find_sep(buf: &[u8]) -> Option<usize> {
    buf.windows(4).position(|w| w == b"\r\n\r\n")
}

fn read_body<S: Read>(conn: &mut Conn<S>, headers: &HashMap<String, String>) -> Result<Vec<u8>> {
    let Some(len) = headers
        .get("content-length")
        .and_then(|v| v.parse::<usize>().ok())
    else {
        return Ok(std::mem::take(&mut conn.buf));
    };
    if len > MAX_BODY {
        return Err(fail("jsrpc body is too large"));
    }
    conn.take(len)
        .map_err(|err| fail(format!("jsrpc body: {err}")))
}

fn write_http<S: Write>(conn: &mut Conn<S>, status: u16, body: &[u8]) -> Result<()> {
    let reason = if status == 200 { "OK" } else { "Error" };
    let head = format!(
        "HTTP/1.1 {status} {reason}\r\nContent-Type: application/json; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\nAccess-Control-Allow-Origin: *\r\n\r\n",
        body.len()
    );
    conn.io
        .write_all(head.as_bytes())
        .and_then(|_| conn.io.write_all(body))
        .and_then(|_| conn.io.flush())
        .map_err(|err| fail(format!("jsrpc http: {err}")))
}

fn handshake_server<S: Read + Write>(
    conn: &mut Conn<S>,
    headers: &HashMap<String, String>,
) -> Result<()> {
    let key = headers
        .get("sec-websocket-key")
        .ok_or_else(|| fail("websocket key is missing"))?;
    let accept = ws_accept(key);
    let resp = format!(
        "HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: {accept}\r\n\r\n"
    );
    conn.io
        .write_all(resp.as_bytes())
        .and_then(|_| conn.io.flush())
        .map_err(|err| fail(format!("websocket: {err}")))
}

fn ws_accept(key: &str) -> String {
    let mut hasher = Sha1::new();
    hasher.update(key.as_bytes());
    hasher.update(WS_GUID.as_bytes());
    base64::engine::general_purpose::STANDARD.encode(hasher.finalize())
}

fn write_text<S: Write>(conn: &mut Conn<S>, value: &Value, mask: bool) -> Result<()> {
    let text = value.to_string();
    write_frame(&mut conn.io, 0x1, text.as_bytes(), mask)
        .map_err(|err| fail(format!("websocket: {err}")))
}

fn read_text<S: Read + Write>(conn: &mut Conn<S>) -> io::Result<String> {
    let payload = read_frame(conn)?;
    Ok(String::from_utf8_lossy(&payload).into_owned())
}

fn read_frame<S: Read + Write>(conn: &mut Conn<S>) -> io::Result<Vec<u8>> {
    let mut acc = Vec::new();
    loop {
        let (opcode, fin, payload) = read_one_frame(conn)?;
        if opcode == 0x8 {
            return Err(io::Error::new(io::ErrorKind::UnexpectedEof, "close"));
        }
        if opcode == 0x9 {
            let _ = write_frame(&mut conn.io, 0xA, &payload, false);
            continue;
        }
        if opcode == 0xA {
            continue;
        }
        acc.extend_from_slice(&payload);
        if fin {
            return Ok(acc);
        }
    }
}

fn read_one_frame<S: Read>(conn: &mut Conn<S>) -> io::Result<(u8, bool, Vec<u8>)> {
    let head = conn.take(2)?;
    let fin = head[0] & 0x80 != 0;
    let opcode = head[0] & 0x0f;
    let masked = head[1] & 0x80 != 0;
    let mut len = (head[1] & 0x7f) as u64;
    if len == 126 {
        let ext = conn.take(2)?;
        len = u16::from_be_bytes([ext[0], ext[1]]) as u64;
    } else if len == 127 {
        let ext = conn.take(8)?;
        let mut bytes = [0u8; 8];
        bytes.copy_from_slice(&ext);
        len = u64::from_be_bytes(bytes);
    }
    if len > MAX_BODY as u64 {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "frame"));
    }
    let mask = if masked { Some(conn.take(4)?) } else { None };
    let mut payload = conn.take(len as usize)?;
    if let Some(mask) = mask {
        for (i, byte) in payload.iter_mut().enumerate() {
            *byte ^= mask[i % 4];
        }
    }
    Ok((opcode, fin, payload))
}

fn write_frame<S: Write>(io: &mut S, opcode: u8, payload: &[u8], mask: bool) -> io::Result<()> {
    let mut header = vec![0x80 | opcode];
    let len = payload.len();
    let mask_bit = if mask { 0x80 } else { 0 };
    if len < 126 {
        header.push(mask_bit | len as u8);
    } else if len < 65_536 {
        header.push(mask_bit | 126);
        header.extend_from_slice(&(len as u16).to_be_bytes());
    } else {
        header.push(mask_bit | 127);
        header.extend_from_slice(&(len as u64).to_be_bytes());
    }
    io.write_all(&header)?;
    if mask {
        let key = mask_key();
        io.write_all(&key)?;
        let mut data = payload.to_vec();
        for (i, byte) in data.iter_mut().enumerate() {
            *byte ^= key[i % 4];
        }
        io.write_all(&data)?;
    } else {
        io.write_all(payload)?;
    }
    io.flush()
}

fn mask_key() -> [u8; 4] {
    let n = next_id().parse::<u32>().unwrap_or(1);
    let t = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.subsec_nanos())
        .unwrap_or(1);
    (n ^ t).to_le_bytes()
}

enum ClientIo {
    Plain(TcpStream),
    Tls(rustls::StreamOwned<rustls::ClientConnection, TcpStream>),
}

impl Read for ClientIo {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        match self {
            ClientIo::Plain(sock) => sock.read(buf),
            ClientIo::Tls(sock) => sock.read(buf),
        }
    }
}

impl Write for ClientIo {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        match self {
            ClientIo::Plain(sock) => sock.write(buf),
            ClientIo::Tls(sock) => sock.write(buf),
        }
    }

    fn flush(&mut self) -> io::Result<()> {
        match self {
            ClientIo::Plain(sock) => sock.flush(),
            ClientIo::Tls(sock) => sock.flush(),
        }
    }
}

impl IoTimeout for ClientIo {
    fn set_read_timeout(&mut self, timeout: Option<Duration>) -> io::Result<()> {
        match self {
            ClientIo::Plain(sock) => sock.set_read_timeout(timeout),
            ClientIo::Tls(sock) => sock.sock.set_read_timeout(timeout),
        }
    }
}

fn dial(
    remote: &Remote,
    trust_pem: Option<&str>,
    timeout: Duration,
    worker: bool,
    group: &str,
) -> Result<Conn<ClientIo>> {
    let addr = resolve(&remote.host, remote.port)?;
    let sock = TcpStream::connect_timeout(&addr, timeout.min(Duration::from_secs(10)))
        .map_err(|err| fail(format!("jsrpc connect: {err}")))?;
    let _ = sock.set_nodelay(true);
    let _ = sock.set_read_timeout(Some(timeout));
    let _ = sock.set_write_timeout(Some(timeout));
    let io = if remote.scheme.tls() {
        crypto();
        let config = client_config(trust_pem)?;
        let name = rustls::pki_types::ServerName::try_from(remote.host.clone())
            .map_err(|_| fail("jsrpc tls name"))?;
        let conn =
            rustls::ClientConnection::new(config, name).map_err(|err| fail(err.to_string()))?;
        ClientIo::Tls(rustls::StreamOwned::new(conn, sock))
    } else {
        ClientIo::Plain(sock)
    };
    let mut conn = Conn::new(io);
    if remote.scheme.ws() {
        let path = if worker {
            format!("{}?group={}&worker=1", remote.path, encode_query(group))
        } else {
            remote.path.clone()
        };
        let key = base64::engine::general_purpose::STANDARD.encode(mask_key());
        let req = format!(
            "GET {path} HTTP/1.1\r\nHost: {host}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Key: {key}\r\nSec-WebSocket-Version: 13\r\n\r\n",
            host = remote.host
        );
        conn.io
            .write_all(req.as_bytes())
            .map_err(|err| fail(format!("websocket: {err}")))?;
        let (head, _, _) = read_http_head(&mut conn)?;
        if !head.contains(" 101 ") {
            return Err(fail(format!("websocket handshake: {head}")));
        }
    }
    Ok(conn)
}

fn resolve(host: &str, port: u16) -> Result<SocketAddr> {
    let mut addrs = (host, port)
        .to_socket_addrs()
        .map_err(|err| fail(format!("jsrpc dns: {err}")))?;
    addrs.next().ok_or_else(|| fail("jsrpc dns: no address"))
}

fn client_config(trust_pem: Option<&str>) -> Result<Arc<rustls::ClientConfig>> {
    crypto();
    let mut roots = rustls::RootCertStore::empty();
    if let Some(pem) = trust_pem {
        let certs = load_certs(pem)?;
        for cert in certs {
            roots.add(cert).map_err(|err| fail(err.to_string()))?;
        }
    } else {
        roots.extend(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
    }
    let config = rustls::ClientConfig::builder()
        .with_root_certificates(roots)
        .with_no_client_auth();
    Ok(Arc::new(config))
}

fn server_config(cert_pem: &str, key_pem: &str) -> Result<Arc<rustls::ServerConfig>> {
    let certs = load_certs(cert_pem)?;
    let key = rustls_pemfile::private_key(&mut std::io::Cursor::new(key_pem.as_bytes()))
        .map_err(|err| fail(format!("jsrpc key: {err}")))?
        .ok_or_else(|| fail("jsrpc key is missing"))?;
    let config = rustls::ServerConfig::builder()
        .with_no_client_auth()
        .with_single_cert(certs, key)
        .map_err(|err| fail(format!("jsrpc tls: {err}")))?;
    Ok(Arc::new(config))
}

fn load_certs(pem: &str) -> Result<Vec<rustls::pki_types::CertificateDer<'static>>> {
    rustls_pemfile::certs(&mut std::io::Cursor::new(pem.as_bytes()))
        .collect::<std::result::Result<Vec<_>, _>>()
        .map_err(|err| fail(format!("jsrpc cert: {err}")))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn echo_server() -> JsRpc {
        let rpc = JsRpc::bind("127.0.0.1:0").unwrap();
        rpc.handle("demo", "echo", |param| Ok(param));
        rpc
    }

    #[test]
    fn http_and_ws_call_a_handler() {
        let rpc = echo_server();
        let http = call(&rpc.url("http"), "demo", "echo", &json!({"n": 2})).unwrap();
        assert_eq!(http, json!({"n": 2}));
        let ws = call(&rpc.url("ws"), "demo", "echo", &json!(true)).unwrap();
        assert_eq!(ws, json!(true));
        let missing = call(&rpc.url("http"), "demo", "nope", &json!(null));
        assert!(missing.is_err());
    }

    #[test]
    fn https_and_wss_call_a_handler() {
        let key = rcgen::KeyPair::generate().unwrap();
        let params = rcgen::CertificateParams::new(vec!["localhost".into()]).unwrap();
        let cert = params.self_signed(&key).unwrap();
        let cert_pem = cert.pem();
        let key_pem = key.serialize_pem();
        let rpc = JsRpc::bind_tls("127.0.0.1:0", &cert_pem, &key_pem).unwrap();
        rpc.handle("demo", "echo", |param| Ok(json!(["ok", param])));
        let https = Endpoint::open(rpc.url("https"))
            .unwrap()
            .trust_pem(cert_pem.clone())
            .call("demo", "echo", &json!(1))
            .unwrap();
        assert_eq!(https, json!(["ok", 1]));
        let wss = Endpoint::open(rpc.url("wss"))
            .unwrap()
            .trust_pem(cert_pem)
            .call("demo", "echo", &json!("z"))
            .unwrap();
        assert_eq!(wss, json!(["ok", "z"]));
    }

    #[test]
    fn worker_socket_answers_an_http_call() {
        let rpc = JsRpc::bind("127.0.0.1:0").unwrap();
        let url = rpc.url("ws");
        let worker = thread::spawn(move || {
            let _ = Endpoint::open(url)
                .unwrap()
                .worker("demo", |_action, param| Ok(json!(["from-worker", param])));
        });
        let mut got = None;
        for _ in 0..50 {
            if let Ok(value) = call(&rpc.url("http"), "demo", "ping", &json!(7)) {
                got = Some(value);
                break;
            }
            thread::sleep(Duration::from_millis(20));
        }
        drop(rpc);
        let _ = worker.join();
        assert_eq!(got, Some(json!(["from-worker", 7])));
    }

    #[test]
    fn action_script_keeps_the_function_text() {
        let script = define_action_script("g", "add", "function(p){return p}");
        assert!(script.contains("function(p){return p}"));
        assert!(script.contains("\"g\""));
        assert!(script.contains("\"add\""));
        let run = run_action_script("g", "add", &json!(1));
        assert!(run.contains("fn(1)"));
        assert_eq!(
            page_result(&json!({"ok": true, "data": 3})).unwrap(),
            json!(3)
        );
    }
}
