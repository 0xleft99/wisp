//! A single main response and a single consistent, visible document snapshot.
use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::sync::{Arc, Mutex};
use wisp::{Browser, ErrorKind, PageResult, Result};

const ASYNC: &str = r#"<!doctype html><title>loading</title>
<main><h1>demo-kit</h1><div hidden>README npm i demo-kit 0.0.0</div>
<p>Loading package…</p></main><script>
addEventListener("load", () => {
    setTimeout(() => {
        document.querySelector("main").innerHTML =
            "<h1>demo-kit</h1><p>2.1.7</p><code>npm i demo-kit</code>";
    }, 30);
    setTimeout(() => {
        document.title="package ready";
        document.querySelector("main").insertAdjacentHTML("beforeend",
            "<h2>README</h2><p>Run the sample locally.</p>");
    }, 150);
});
</script>"#;
const REFUSAL_BODY: &str = "<main>demo-kit 2.1.7 npm i demo-kit README</main>";
const NEED: &[&str] = &["demo-kit", "npm  i\ndemo-kit", "Readme"];

#[test]
fn package_text_must_coexist_and_belong_to_one_accepted_response() -> Result<()> {
    let socket = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let base = format!("http://{}", socket.local_addr().unwrap());
    let requests = Arc::new(Mutex::new(Vec::new()));
    let seen = requests.clone();
    std::thread::spawn(move || {
        for mut stream in socket.incoming().flatten() {
            let _ = stream.set_read_timeout(Some(std::time::Duration::from_secs(2)));
            let mut lines = BufReader::new(&stream).lines();
            let Some(Ok(first)) = lines.next() else {
                continue;
            };
            let path = first.split_whitespace().nth(1).unwrap_or("/");
            for header in lines.map_while(|line| line.ok()) {
                if header.is_empty() {
                    break;
                }
            }
            let visit = {
                let mut log = seen.lock().unwrap();
                log.push(path.to_owned());
                log.iter().filter(|p| *p == path).count()
            };
            let (status, body) = match path {
                "/replace" | "/replace-denied" | "/replace-verify" if visit == 1 => (
                    "200 OK",
                    r#"<title>temporary</title><main>First generation only</main>
                       <script>addEventListener("load",()=>setTimeout(()=>location.replace(location.href),80))</script>"#,
                ),
                "/replace" => ("200 OK", ASYNC),
                "/replace-denied" => ("403 Forbidden", REFUSAL_BODY),
                "/replace-verify" => ("200 OK\r\ncf-mitigated: challenge", REFUSAL_BODY),
                "/package" => ("200 OK", ASYNC),
                "/next" => ("200 OK", "<title>unrelated</title><main>different</main>"),
                "/challenge" => ("403 Forbidden\r\ncf-mitigated: challenge", REFUSAL_BODY),
                "/aux" => (
                    "200 OK",
                    r#"<main>demo-kit README npm i demo-kit</main><img src="/failed-image">"#,
                ),
                "/failed-image" => ("403 Forbidden", "no image"),
                "/forbidden" => ("403 Forbidden", REFUSAL_BODY),
                "/verify" => ("200 OK\r\ncf-mitigated: challenge", REFUSAL_BODY),
                "/limit" => ("429 Too Many Requests", REFUSAL_BODY),
                "/empty" => ("200 OK", "<p hidden>empty</p>"),
                "/split" => (
                    "200 OK",
                    r#"<main>demo-kit npm i demo-kit</main>
                    <script>setTimeout(()=>document.querySelector('main').textContent='README',80)</script>"#,
                ),
                _ => ("404 Not Found", ""),
            };
            let _ = write!(
                stream,
                "HTTP/1.1 {status}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
        }
    });
    // Both same-page deadlines start at submission. The second includes cold
    // WebView creation and the first navigation. Use the normal deadline here
    // and keep the short timeout specific to the negative split-content case.
    let browser = Browser::new()?;
    let page = browser.as_async();
    let package = page.open_document(&format!("{base}/package"), NEED);
    let other = page.open_document(&format!("{base}/next"), &[]);
    let other = other.block()?;
    assert_eq!(other.document.unwrap().title, "unrelated");
    let read = package.block()?;
    assert_eq!(read.outcome, PageResult::Content);
    let doc = read.document.unwrap();
    assert_eq!(read.nav.status, Some(200));
    assert_eq!(read.nav.url.as_deref(), Some(doc.url.as_str()));
    assert_eq!(doc.url, format!("{base}/package"));
    assert_eq!(doc.title, "package ready");
    for s in [
        "demo-kit",
        "2.1.7",
        "npm i demo-kit",
        "README",
        "Run the sample locally.",
    ] {
        assert!(doc.text.contains(s) && doc.markdown.contains(s), "{s}");
    }
    assert!(!doc.text.contains("0.0.0") && !doc.markdown.contains("Loading package"));
    for (name, status, expected) in [
        ("challenge", 403, PageResult::Challenge),
        ("forbidden", 403, PageResult::AccessDenied),
        ("verify", 200, PageResult::Challenge),
        ("limit", 429, PageResult::RateLimited),
        ("empty", 200, PageResult::Empty),
    ] {
        let read = browser.open_document(
            &format!("{base}/{name}"),
            if name == "empty" {
                &[]
            } else if name == "challenge" {
                NEED
            } else {
                &["never appears"]
            },
        )?;
        assert_eq!((read.nav.status, read.outcome), (Some(status), expected));
        assert!(read.document.is_none());
    }
    let mut split = browser
        .read_options(&format!("{base}/split"))
        .timeout_secs(2);
    for text in NEED {
        split = split.require(text);
    }
    assert_eq!(split.send().unwrap_err().kind, ErrorKind::Timeout);
    let recovered = browser.open_document(&format!("{base}/aux"), NEED)?;
    assert_eq!(recovered.outcome, PageResult::Content);
    assert_eq!(recovered.nav.status, Some(200));
    assert!(recovered.document.unwrap().text.contains("npm i demo-kit"));
    // Normal client-side replacement is initiated by the page, never by the reader.
    let replaced = browser.open_document(&format!("{base}/replace"), NEED)?;
    assert_eq!(replaced.outcome, PageResult::Content);
    assert_eq!(replaced.nav.status, Some(200));
    let payload = replaced.document.unwrap();
    assert_eq!(payload.title, "package ready");
    assert!(payload.text.contains("Run the sample locally."));
    assert!(!payload.text.contains("First generation"));
    for (path, expected) in [
        ("replace-denied", PageResult::AccessDenied),
        ("replace-verify", PageResult::Challenge),
    ] {
        let refusal = browser.open_document(&format!("{base}/{path}"), NEED)?;
        assert_eq!(refusal.outcome, expected);
        assert!(refusal.document.is_none());
    }
    let log = requests.lock().unwrap();
    for path in ["/replace", "/replace-denied", "/replace-verify"] {
        assert_eq!(log.iter().filter(|s| *s == path).count(), 2, "{path}");
    }
    for path in [
        "/package",
        "/challenge",
        "/aux",
        "/failed-image",
        "/next",
        "/forbidden",
        "/verify",
        "/limit",
        "/empty",
        "/split",
    ] {
        assert_eq!(log.iter().filter(|v| *v == path).count(), 1, "{path}");
    }
    Ok(())
}
