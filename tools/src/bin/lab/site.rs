//! Local fixtures only. Count actual HTTP requests, not scheduled loads.
use serde_json::json;
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    io::{self, BufRead, BufReader, Read, Write},
    net::{TcpListener, TcpStream},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::Duration,
};

#[derive(Default)]
pub struct Stats {
    pub counts: BTreeMap<String, usize>,
    pub visits: Vec<usize>,
    pub hashes: BTreeSet<Vec<u8>>,
    pub connections: usize,
    pub bytes: usize,
}

pub struct Site {
    pub port: u16,
    pub stats: Arc<Mutex<Stats>>,
    stopped: Arc<AtomicBool>,
}
impl Site {
    pub fn start(case: &str) -> io::Result<Self> {
        let listener = TcpListener::bind(("127.0.0.1", 0))?;
        let port = listener.local_addr()?.port();
        let stats = Arc::new(Mutex::new(Stats::default()));
        let counts = stats.clone();
        let stopped = Arc::new(AtomicBool::new(false));
        let stop = stopped.clone();
        let data = Arc::new(Fixtures::new(case));
        thread::spawn(move || {
            for socket in listener.incoming().flatten() {
                if stop.load(Ordering::Acquire) {
                    break;
                };
                let stats = counts.clone();
                stats.lock().unwrap().connections += 1;
                let files = data.clone();
                thread::spawn(move || {
                    let _ = files.serve(socket, &stats);
                });
            }
        });
        Ok(Self {
            port,
            stats,
            stopped,
        })
    }
}

impl Drop for Site {
    fn drop(&mut self) {
        // Signal before waking accept. Each probe owns its listener.
        self.stopped.store(true, Ordering::Release);
        let _ = TcpStream::connect(("127.0.0.1", self.port));
    }
}

pub fn variants(case: &str) -> usize {
    match case {
        "unique" | "pixels" | "dense" | "inspect" => 24,
        "mixed" => 12,
        "small" => 0,
        _ => 1,
    }
}
fn image(side: u32, i: u8, dense: bool) -> Vec<u8> {
    let mut raw = Vec::with_capacity((side * side * 3) as usize);
    for y in 0..side {
        for x in 0..side {
            let rgb = if dense {
                [(x as u8).wrapping_add(i), y as u8, (y >> 8) as u8]
            } else {
                [10 + i, 70, 190]
            };
            raw.extend_from_slice(&rgb);
        }
    }
    let mut bytes = Vec::new();
    let mut encoder = png::Encoder::new(&mut bytes, side, side);
    encoder.set_color(png::ColorType::Rgb);
    encoder.set_filter(if dense {
        png::Filter::Sub
    } else {
        png::Filter::NoFilter
    });
    encoder
        .write_header()
        .unwrap()
        .write_image_data(&raw)
        .unwrap();
    bytes
}

struct Fixtures {
    case: String,
    images: Vec<Vec<u8>>,
    cards: String,
}
impl Fixtures {
    fn new(case: &str) -> Self {
        let side = if case == "dom" { 64 } else { 1024 };
        let memory = matches!(
            case,
            "small"
                | "images"
                | "dom"
                | "heavy"
                | "motion"
                | "burst"
                | "mixed"
                | "unique"
                | "pixels"
                | "dense"
                | "inspect"
        );
        let images = if memory {
            (0..variants(case))
                .map(|i| image(side, i as u8, matches!(case, "dense" | "inspect")))
                .collect()
        } else {
            vec![]
        };
        let cards = if memory && !matches!(case, "small" | "images") {
            (0..2000).map(|i|format!("<article><h2>Part {i}</h2><p>Line <b>{i}</b> / content * _</p><button>Open {i}</button></article>")).collect()
        } else if matches!(case, "large" | "spa" | "actions") {
            (0..5000)
                .map(|i| format!("<li><span><b>item-{i}</b></span></li>"))
                .collect()
        } else {
            String::new()
        };
        Self {
            case: case.to_owned(),
            images,
            cards,
        }
    }
    fn doc(&self, key: usize) -> String {
        let case = &self.case;
        let mut images = String::new();
        if !self.images.is_empty() {
            for i in 0..24 {
                images += &format!(r#"<img width="48" height="48" src="/pixel/{key}/{i}">"#)
            }
        }
        format!(
            r#"<!doctype html><meta charset=utf-8><title>test-{key}</title><link rel="stylesheet" href="/css/{key}"><main>{images}{}</main><script src="/script/{case}/{key}"></script>"#,
            self.cards
        )
    }
    fn html(&self, title: &str) -> String {
        let (head, script) = match self.case.as_str() {
            "cache" => (r#"<link rel="stylesheet" href="/app.css">"#, ""),
            "spa" => (
                "",
                "setTimeout(()=>document.querySelector('#result').textContent='dynamic-ready',450)",
            ),
            "wait" => (
                "",
                "setTimeout(()=>{let p=document.createElement('p');p.id='done';p.textContent='done';document.body.appendChild(p)},750)",
            ),
            "animation" => (
                "<style>@keyframes pulse{from{opacity:.4}to{opacity:1}}h1{animation:pulse .2s infinite alternate}</style>",
                "window.framesDone=0;let begin=performance.now();requestAnimationFrame(function f(){window.framesDone++;if(performance.now()-begin<750)requestAnimationFrame(f);else document.title='finished'})",
            ),
            c if c.starts_with("batch") => {
                thread::sleep(Duration::from_millis(80));
                (
                    "",
                    "setTimeout(()=>document.querySelector('#result').textContent='dynamic-ready',60)",
                )
            }
            _ => ("", ""),
        };
        format!(
            r#"<!doctype html><meta charset=utf-8><title>{title}</title>{head}<main><h1>Verified content</h1><button onclick="if(event.isTrusted)document.title='clicked'">Save</button><div id="result"></div>{}</main><script>{script}</script>"#,
            self.cards
        )
    }
    fn serve(&self, mut sock: TcpStream, stats: &Mutex<Stats>) -> io::Result<()> {
        sock.set_read_timeout(Some(Duration::from_secs(10)))?;
        sock.set_write_timeout(Some(Duration::from_secs(10)))?;
        let mut input = BufReader::new(sock.try_clone()?);
        loop {
            let mut req = String::new();
            if input.by_ref().take(8192).read_line(&mut req)? == 0 {
                return Ok(());
            }
            let Some(url) = req
                .strip_prefix("GET ")
                .and_then(|s| s.split_whitespace().next())
            else {
                return Ok(());
            };
            let mut header = String::new();
            loop {
                header.clear();
                if input.by_ref().take(8192).read_line(&mut header)? == 0 {
                    return Ok(());
                }
                if header == "\r\n" {
                    break;
                }
            }
            let parts: Vec<_> = url
                .split('?')
                .next()
                .unwrap()
                .trim_start_matches('/')
                .split('/')
                .collect();
            let kind = parts[0];
            let index = parts.last().and_then(|s| s.parse::<usize>().ok());
            let html = "text/html; charset=utf-8";
            let (mime, body) = match (kind, index) {
                ("doc", Some(i)) => (html, self.doc(i).into_bytes()),
                ("css", _) => (
                    "text/css",
                    b"main{color:rgb(5,15,25)}article{display:flex;gap:10px}h2{font-size:16px}"
                        .to_vec(),
                ),
                ("script", _) => {
                    let size = if self.case == "burst" { 112 } else { 8 };
                    let mut js = format!(
                        "window.scratch=new Uint8Array({size}*1024*1024);scratch.fill(7);const p=document.createElement('p');p.textContent='ready-'+scratch[0];document.body.append(p)"
                    );
                    if self.case == "motion" {
                        js += ";window.motion=new Promise(resolve=>{let k=0;function step(){p.style.transform='translateX('+(++k%10)+'px)';if(k==60)resolve(k);else requestAnimationFrame(step)}requestAnimationFrame(step)});"
                    }
                    ("text/javascript", js.into_bytes())
                }
                ("pixel", Some(i)) if !self.images.is_empty() => {
                    ("image/png", self.images[i % self.images.len()].clone())
                }
                ("app.css", _) => ("text/css", b"body{color:rgb(1,2,3)}".to_vec()),
                ("cpu", Some(i)) => {
                    stats.lock().unwrap().visits.push(i);
                    (html,format!("<!doctype html><main>row-{i}</main><script>let x=17;for(let i=0;i<8000000;i++)x=(Math.imul(x,1664525)+1013904223)>>>0;document.title=String(x)</script>").into_bytes())
                }
                (s, _) if s == self.case => (
                    html,
                    self.html(&index.map_or_else(|| self.case.clone(), |i| i.to_string()))
                        .into_bytes(),
                ),
                _ => {
                    sock.write_all(b"HTTP/1.1 204 No Content\r\n\r\n")?;
                    continue;
                }
            };
            {
                let mut s = stats.lock().unwrap();
                *s.counts.entry(kind.to_owned()).or_default() += 1;
                s.bytes += body.len();
                if kind == "pixel" {
                    s.hashes.insert(Sha256::digest(&body).to_vec());
                }
            }
            let cache = if kind == "app.css" {
                "public, max-age=3600"
            } else {
                "no-store"
            };
            let mut response=format!("HTTP/1.1 200 OK\r\nContent-Type: {mime}\r\nCache-Control: {cache}\r\nContent-Length: {}\r\n\r\n",body.len()).into_bytes();
            response.extend_from_slice(&body);
            sock.write_all(&response)?;
        }
    }
}
impl Stats {
    pub fn update(&self, row: &mut serde_json::Value) {
        row["requests"] = json!(self.counts.values().sum::<usize>());
        row["connections"] = json!(self.connections);
        row["assets"] = json!(self.counts.get("app.css").copied().unwrap_or_default());
        row["payload_bytes"] = json!(self.bytes);
        row["counts"] = json!(self.counts);
        row["variants"] = json!(self.hashes.len());
    }
}
