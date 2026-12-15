//! Offline browser acceptance probe. No external site, credentials or JS runtime.
use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use wisp::{Browser, NavigationStatus, PageResult, Resources};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

fn respond(mut stream: TcpStream, seen: &Mutex<Vec<String>>) -> std::io::Result<()> {
    stream.set_read_timeout(Some(Duration::from_secs(3)))?;
    let mut reader = BufReader::new(&stream);
    let mut request = String::new();
    reader.read_line(&mut request)?;
    let path = request.split_whitespace().nth(1).unwrap_or("/");
    for line in reader.lines() {
        if line?.is_empty() {
            break;
        }
    }
    seen.lock().unwrap().push(path.to_owned());
    let (status, mime, body) = match path {
        "/" => ("200 OK", "text/html", include_str!("fixtures/package.html")),
        "/style.css" => ("200 OK", "text/css", "#private { display: none; }"),
        "/frame" => (
            "200 OK",
            "text/html",
            "<p>child</p><script>parent.postMessage('ready',location.origin)</script>",
        ),
        "/worker.js" => (
            "200 OK",
            "text/javascript",
            "onmessage=e=>postMessage(e.data.toUpperCase())",
        ),
        "/app/index" => (
            "200 OK",
            "text/html",
            include_str!("fixtures/environment.html"),
        ),
        "/app/reload" => ("200 OK", "text/html", include_str!("fixtures/reload.html")),
        "/app/worker.js" => (
            "200 OK",
            "text/javascript",
            include_str!("fixtures/worker.js"),
        ),
        "/failed" => (
            "200 OK",
            "text/html",
            "<script>throw new Error('local failure')</script>",
        ),
        "/hidden" => (
            "200 OK",
            "text/html",
            "<div style='display:none'>hidden</div>",
        ),
        "/disconnect" => return Ok(()),
        "/challenge200" => ("200 OK\r\ncf-mitigated: challenge", "text/html", "notice"),
        "/details" => ("200 OK", "text/plain", "1.2.3"),
        "/challenge" => (
            "403 Forbidden\r\ncf-mitigated: challenge",
            "text/html",
            "verification",
        ),
        "/denied" => ("403 Forbidden", "text/html", "denied"),
        "/limited" => ("429 Too Many Requests", "text/html", "limited"),
        "/empty" => ("200 OK", "text/html", "<title>not a document</title>"),
        _ => ("404 Not Found", "text/plain", "missing"),
    };
    write!(stream, "HTTP/1.1 {status}\r\nContent-Type: {mime}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len())
}

fn main() -> Result<()> {
    let listener = TcpListener::bind(("127.0.0.1", 0))?;
    let base = format!("http://{}", listener.local_addr()?);
    let seen = Arc::new(Mutex::new(Vec::new()));
    let log = Arc::clone(&seen);
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let _ = respond(stream, &log);
        }
    });
    let args: Vec<_> = std::env::args().collect();
    let count = if args.iter().any(|x| x == "--stress") {
        100
    } else {
        1
    };
    let start = Instant::now();
    let mut page = Browser::builder().timeout_ms(5000).launch()?;
    if args.iter().any(|x| x == "--explicit") {
        page.set_resources(Resources::all())?;
    }
    println!("launch_us={}", start.elapsed().as_micros());
    if args.iter().any(|x| x == "--launch-only") {
        return Ok(());
    }
    if let Some(pos) = args.iter().position(|x| x == "--cli") {
        let cli = args
            .get(pos + 1)
            .ok_or("--cli requires a local binary path")?;
        let output = std::process::Command::new(cli)
            .args([
                "fetch",
                "--dump",
                "semantic_tree_text",
                "--wait-script",
                "document.title === 'ready'",
            ])
            .arg(format!("{base}/"))
            .output()?;
        assert!(
            output.status.success(),
            "CLI failed: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        let tree = String::from_utf8(output.stdout)?;
        for content in ["Local package", "1.2.3", "Install locally", "Versions"] {
            assert!(tree.contains(content), "missing {content}: {tree}");
        }
        assert!(!tree.contains("Not visible"));
        println!("CLI semantic output passed");
        for (path, expected) in [
            ("details", "content"),
            ("challenge", "challenge"),
            ("challenge200", "challenge"),
            ("denied", "access_denied"),
            ("limited", "rate_limited"),
            ("empty", "empty"),
            ("hidden", "empty"),
            ("missing", "http_error"),
            ("failed", "render_error"),
            ("disconnect", "network_error"),
        ] {
            let result = std::process::Command::new(cli)
                .args([
                    "fetch",
                    "--dump",
                    "markdown",
                    "--json",
                    "--fail-on-http-error",
                ])
                .arg(format!("{base}/{path}"))
                .output()?;
            let doc: serde_json::Value = serde_json::from_slice(&result.stdout)?;
            assert_eq!(doc["page_result"], expected, "{path}: {doc}");
            if matches!(path, "challenge" | "denied" | "limited" | "missing") {
                assert_eq!(result.status.code(), Some(22));
            }
            if path == "disconnect" {
                assert!(!result.status.success());
            }
        }
        println!("CLI outcomes passed");
    }
    for i in 1..=count {
        page.open(&format!("{base}/"))?;
        let nav = page.last_nav()?;
        assert_eq!(nav.disposition(), NavigationStatus::Document);
        page.wait_title("ready", 3000)?;
        assert_eq!(page.page_result()?, PageResult::Content);
        assert_eq!(page.eval_text("h1")?, "Local package");
        assert_eq!(page.eval_text("#version")?, "1.2.3");
        assert_eq!(page.eval_text("#readme")?, "Install locally");
        assert_eq!(
            page.eval_value("getComputedStyle(document.querySelector('#private')).display")?,
            "none"
        );
        assert_eq!(
            page.eval_value("sessionStorage.getItem('visits')")?,
            i.to_string()
        );
        page.click("#tab")?;
        page.wait_title("selected", 1500)?;
        if i == 1 || i % 10 == 0 {
            println!(
                "navigation={i} elapsed_ms={} heap_used={}",
                start.elapsed().as_millis(),
                page.heap_stats()?.used
            );
        }
        let mut paths = seen.lock().unwrap();
        if !args.iter().any(|x| x == "--explicit") {
            assert!(!paths.iter().any(|path| path == "/media"));
        }
        paths.clear();
    }
    for (path, expected) in [
        ("challenge", NavigationStatus::Challenge),
        ("denied", NavigationStatus::Denied),
        ("limited", NavigationStatus::RateLimited),
    ] {
        page.open(&format!("{base}/{path}"))?;
        assert_eq!(page.last_nav()?.disposition(), expected);
    }
    for (path, expected) in [
        ("challenge", PageResult::Challenge),
        ("denied", PageResult::AccessDenied),
        ("limited", PageResult::RateLimited),
        ("missing", PageResult::HttpError),
        ("empty", PageResult::Empty),
    ] {
        assert_eq!(page.open_result(&format!("{base}/{path}"))?, expected);
    }
    assert!(page.eval_text("#readme").is_err());
    if args.iter().any(|arg| arg == "--environment") {
        for path in ["app/index", "app/reload"] {
            page.open(&format!("{base}/{path}"))?;
            page.wait_script("document.title !== 'starting'", 5000)?;
            assert_eq!(page.eval_text("#result")?, "all checks passed", "{path}");
            assert_eq!(page.page_result()?, PageResult::Content);
        }
        println!("environment and reload passed");
    }
    seen.lock().unwrap().clear();
    page.set_resources(Resources::none())?;
    page.open(&format!("{base}/"))?;
    page.pump(50)?;
    let paths = seen.lock().unwrap();
    assert!(paths.iter().any(|path| path == "/"));
    for blocked in ["/style.css", "/frame", "/worker.js", "/media"] {
        assert!(
            !paths.iter().any(|path| path == blocked),
            "unexpected request: {blocked}"
        );
    }
    println!("local acceptance passed");
    Ok(())
}
