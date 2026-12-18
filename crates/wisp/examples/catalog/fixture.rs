//! Disposable, synthetic HTTP origin for this example only.
use std::{
    io::{self, BufRead, BufReader, Read, Write},
    net::{SocketAddr, TcpListener, TcpStream},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    thread::{self, JoinHandle},
    time::Duration,
};
use wisp::{Error, ErrorKind, Result, Value, json};

type Headers = std::collections::BTreeMap<String, String>;
type Requests = Arc<Mutex<Vec<(String, Headers)>>>;

pub struct Site {
    pub url: String,
    addr: SocketAddr,
    done: Arc<AtomicBool>,
    worker: Option<JoinHandle<()>>,
    #[cfg(test)]
    pub requests: Requests,
}

impl Site {
    pub fn start() -> Result<Self> {
        let convert = |e: io::Error| Error::new(ErrorKind::Internal, e.to_string());
        let socket = TcpListener::bind(("127.0.0.1", 0)).map_err(convert)?;
        let addr = socket.local_addr().map_err(convert)?;
        let done = Arc::new(AtomicBool::new(false));
        let stop = done.clone();
        let requests = Requests::default();
        let seen = requests.clone();
        let worker = thread::spawn(move || {
            for conn in socket.incoming().flatten() {
                if stop.load(Ordering::Acquire) {
                    break;
                }
                let _ = serve(conn, &seen);
            }
        });
        Ok(Self {
            url: format!("http://{addr}/catalog"),
            addr,
            done,
            worker: Some(worker),
            #[cfg(test)]
            requests,
        })
    }
}
impl Drop for Site {
    fn drop(&mut self) {
        self.done.store(true, Ordering::Release);
        let _ = TcpStream::connect(self.addr);
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

fn serve(mut stream: TcpStream, requests: &Requests) -> io::Result<()> {
    stream.set_read_timeout(Some(Duration::from_secs(3)))?;
    let mut input = BufReader::new(&stream);
    let mut first = String::new();
    input.read_line(&mut first)?;
    let mut words = first.split_whitespace();
    let (Some(method), Some(path)) = (words.next(), words.next()) else {
        return Ok(());
    };
    let mut length = 0;
    let mut started = false;
    let mut is_json = false;
    let mut headers = Headers::new();
    for line in input.by_ref().lines() {
        let line = line?;
        if line.is_empty() {
            break;
        }
        if let Some((k, v)) = line.split_once(':') {
            let k = k.to_ascii_lowercase();
            let v = v.trim();
            match k.as_str() {
                "content-length" => length = v.parse().unwrap_or(0),
                "cookie" => started = v.split(';').any(|s| s.trim() == "catalog_demo=started"),
                "content-type" => is_json = v.starts_with("application/json"),
                "user-agent"
                | "accept-language"
                | "sec-ch-ua"
                | "sec-ch-ua-mobile"
                | "sec-ch-ua-platform"
                | "sec-ch-ua-full-version-list" => {
                    headers.insert(k, v.into());
                }
                _ => {}
            }
        }
    }
    if length > 4096 {
        return Ok(());
    }
    let mut body = vec![0; length];
    input.read_exact(&mut body)?;
    if matches!(path, "/catalog" | "/stock" | "/quote") {
        requests.lock().unwrap().push((path.into(), headers));
    }
    let json_type = "application/json";
    let (code, mime, content) = match (method, path) {
        ("GET", "/catalog") => (
            "200 OK",
            "text/html; charset=utf-8",
            include_str!("catalog.html"),
        ),
        (_, "/stock" | "/quote") if !started => ("401 Unauthorized", json_type, "{}"),
        ("GET", "/stock") => ("200 OK", json_type, r#"{"available":7}"#),
        ("POST", "/quote")
            if is_json
                && serde_json::from_slice::<Value>(&body).ok()
                    == Some(json!({"sku":"R1","quantity":2})) =>
        {
            ("200 OK", json_type, r#"{"sku":"R1","total_cents":11800}"#)
        }
        ("POST", "/quote") => ("400 Bad Request", json_type, "{}"),
        _ => ("404 Not Found", json_type, "{}"),
    };
    write!(
        stream,
        "HTTP/1.1 {code}\r\nContent-Type: {mime}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n{content}",
        content.len()
    )
}
