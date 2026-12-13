//! Generic contract: automation + protocol share one origin and one cookie jar.
//! `Patch::site` only spoofs JS `location`. Cookie / XHR / `page.req` follow
//! the engine-committed URL.

use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use wisp::{Browser, Patch, Session};

fn main() {
    match run() {
        Ok(()) => {
            println!("ALL PASS");
        }
        Err(err) => {
            eprintln!("FAIL: {err}");
            std::process::exit(1);
        }
    }
}

fn run() -> Result<(), wisp::Error> {
    let mut page = Browser::launch()?;
    patch_does_not_commit(&mut page)?;
    origin_then_protocol(&mut page)?;
    drop(page);
    protocol_then_play()?;
    origin_html_then_protocol()?;
    Ok(())
}

fn patch_does_not_commit(page: &mut Browser) -> Result<(), wisp::Error> {
    // `launch` has no document yet. about:blank is a real frame; Patch is not.
    if page.page_count() == 0 {
        page.open("about:blank")?;
    }
    assert!(
        page.is_blank(),
        "launch url={}",
        page.url().unwrap_or_default()
    );
    page.patch(
        Patch::site("https://www.example.com/login")
            .referrer("https://www.example.com/")
            .title("登录")
            .stealth(),
    )?;
    let href = page.eval("String(location.href)").unwrap_or_default();
    let committed = page.url().unwrap_or_default();
    assert!(
        page.is_blank(),
        "Patch::site must not change committed url={committed}"
    );
    assert!(!page.origin_ready("https://www.example.com/"));
    if href.contains("example.com") {
        println!("PASS patch spoofs JS location, committed stays {committed}");
    } else {
        println!("PASS patch ≠ commit (native location.href={href}, url={committed})");
    }
    Ok(())
}

fn origin_then_protocol(page: &mut Browser) -> Result<(), wisp::Error> {
    let (url, seen, join) = local_origin_server();
    assert!(
        page.ensure_origin(&url)?,
        "ensure_origin failed url={} committed={}",
        url,
        page.url()?
    );
    assert!(!page.is_blank(), "after ensure_origin {}", page.url()?);
    assert!(page.origin_ready(&url), "ready committed={}", page.url()?);

    page.eval("document.cookie='tok=abc; path=/'")?;
    let from_doc = page.document_cookie("tok")?;
    assert_eq!(
        from_doc.as_deref(),
        Some("abc"),
        "document.cookie after real origin"
    );
    let from_jar = page.cookie("tok")?;
    assert_eq!(from_jar.as_deref(), Some("abc"), "jar after real origin");

    let api = format!("{url}api");
    let res = page
        .req("GET", &api)
        .header("Accept", "application/json")
        .timeout_ms(8_000)
        .send()?;
    assert!(res.ok, "protocol GET /api {}", res.status);
    let body = res.text();
    assert!(body.contains("ok"), "protocol body {body}");

    let _ = join.join();
    let hits = seen.lock().unwrap_or_else(|e| e.into_inner());
    let api_hit = hits.iter().find(|h| h.contains("GET /api"));
    assert!(api_hit.is_some(), "no protocol GET /api in {hits:?}");
    assert!(
        api_hit.unwrap().contains("tok=abc"),
        "protocol request must carry page cookie: {}",
        api_hit.unwrap()
    );
    println!("PASS ensure_origin + document.cookie + page.req same jar");
    Ok(())
}

/// Protocol GET (no SPA), then `play` so JS / cookie write run at that origin.
fn protocol_then_play() -> Result<(), wisp::Error> {
    let (url, seen, join) = local_origin_server();
    let mut sess = Session::protocol()?;
    let fetched = sess.get(&url)?;
    assert!(fetched.ok, "protocol GET {}", fetched.status);
    assert!(fetched.text().contains("Origin"), "fetched html");

    let played = sess.play(&fetched)?;
    let page = sess.browser();
    assert!(
        !page.is_blank(),
        "play must commit origin url={}",
        page.url()?
    );
    assert!(
        page.origin_ready(&url) || played.url.contains("127.0.0.1"),
        "play origin committed={} played={}",
        page.url()?,
        played.url
    );

    page.eval("document.cookie='sid=p1; path=/'")?;
    assert_eq!(
        page.document_cookie("sid")?.as_deref(),
        Some("p1"),
        "cookie after play"
    );

    let api = format!("{url}api");
    let res = page
        .req("GET", &api)
        .header("Accept", "application/json")
        .timeout_ms(8_000)
        .send()?;
    assert!(res.ok, "protocol GET /api after play {}", res.status);

    let _ = join.join();
    let hits = seen.lock().unwrap_or_else(|e| e.into_inner());
    let api_hit = hits.iter().find(|h| h.contains("GET /api"));
    assert!(api_hit.is_some(), "no play-path GET /api in {hits:?}");
    assert!(
        api_hit.unwrap().contains("sid=p1"),
        "play-path protocol must carry cookie: {}",
        api_hit.unwrap()
    );
    println!("PASS Session::protocol GET + play + page.req");
    Ok(())
}

/// Stub at the host — cookie / `page.req` work, live HTML is not loaded.
fn origin_html_then_protocol() -> Result<(), wisp::Error> {
    let (url, seen, join) = local_origin_server();
    let mut sess = Session::protocol()?;
    assert!(
        sess.ensure_origin_html(
            &url,
            "<!doctype html><html><head></head><body>stub</body></html>"
        )?,
        "ensure_origin_html failed url={} committed={}",
        url,
        sess.browser().url().unwrap_or_default()
    );
    let page = sess.browser();
    assert!(
        !page.is_blank(),
        "html origin must commit url={}",
        page.url()?
    );
    assert!(
        page.origin_ready(&url) || page.url()?.contains("127.0.0.1"),
        "html origin committed={}",
        page.url()?
    );
    let html = page.html().unwrap_or_default();
    assert!(html.contains("stub"), "played html={html}");
    assert!(
        !html.contains("<title>Origin</title>"),
        "live body must not load: {html}"
    );

    page.eval("document.cookie='sid=html; path=/'")?;
    assert_eq!(
        page.document_cookie("sid")?.as_deref(),
        Some("html"),
        "cookie after ensure_origin_html"
    );

    let api = format!("{url}api");
    let res = page
        .req("GET", &api)
        .header("Accept", "application/json")
        .timeout_ms(8_000)
        .send()?;
    assert!(res.ok, "protocol GET /api after html origin {}", res.status);

    let _ = join.join();
    let hits = seen.lock().unwrap_or_else(|e| e.into_inner());
    let api_hit = hits.iter().find(|h| h.contains("GET /api"));
    assert!(api_hit.is_some(), "no html-origin GET /api in {hits:?}");
    assert!(
        api_hit.unwrap().contains("sid=html"),
        "html-origin protocol must carry cookie: {}",
        api_hit.unwrap()
    );
    println!("PASS ensure_origin_html stub + document.cookie + page.req");
    Ok(())
}

fn local_origin_server() -> (String, Arc<Mutex<Vec<String>>>, std::thread::JoinHandle<()>) {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
    listener.set_nonblocking(true).ok();
    let port = listener.local_addr().expect("addr").port();
    let seen = Arc::new(Mutex::new(Vec::new()));
    let seen2 = seen.clone();
    let h = std::thread::spawn(move || {
        let start = Instant::now();
        while start.elapsed() < Duration::from_secs(10) {
            match listener.accept() {
                Ok((mut s, _)) => {
                    let mut buf = [0u8; 4096];
                    let n = s.read(&mut buf).unwrap_or(0);
                    let req = String::from_utf8_lossy(&buf[..n]).into_owned();
                    seen2
                        .lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .push(req.clone());
                    let api = req.contains("GET /api");
                    let body: &[u8] = if api {
                        b"{\"ok\":true}"
                    } else {
                        b"<html><title>Origin</title><body>ok</body></html>"
                    };
                    let ctype = if api { "application/json" } else { "text/html" };
                    let head = format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: {ctype}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        body.len()
                    );
                    let _ = s.write_all(head.as_bytes());
                    let _ = s.write_all(body);
                }
                Err(err) if err.kind() == std::io::ErrorKind::WouldBlock => {
                    std::thread::sleep(Duration::from_millis(15));
                }
                Err(_) => break,
            }
        }
    });
    (format!("http://127.0.0.1:{port}/"), seen, h)
}
