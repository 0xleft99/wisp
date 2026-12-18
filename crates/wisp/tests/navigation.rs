//! Compare the main response with the status actually sent by the loopback server.
//! An invented success or a second fetch is a regression.
use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::sync::{Arc, Mutex};
use wisp::{Browser, LoadPhase, NavigationStatus, PageEvent, PageResult, Result};

#[test]
fn observe_navigation_without_replaying_it() -> Result<()> {
    let socket = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let base = format!("http://{}", socket.local_addr().unwrap());
    let paths = Arc::new(Mutex::new(Vec::new()));
    let seen = paths.clone();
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
            seen.lock().unwrap().push(path.to_string());
            let (status, body) = match path {
                "/one" => ("200 OK", "<title>One</title><main>alpha</main>"),
                "/redirect" => ("302 Found\r\nLocation: /two", ""),
                "/two" => ("200 OK", "<title>Two</title><main>beta</main>"),
                "/blocked" => ("403 Forbidden", "<title>Denied</title><p>not usable</p>"),
                "/notice" => ("200 OK\r\ncf-mitigated: challenge", "<p>intermediate</p>"),
                "/no-content" => ("200 OK", "<body hidden>empty</body>"),
                "/sub" => ("200 OK", "<main>ok</main><iframe src='/child'></iframe>"),
                "/child" => ("403 Forbidden", "<p>child</p>"),
                "/limited" => ("429 Too Many Requests", "<main>not content</main>"),
                "/third" => ("201 Created", "<main>third</main>"),
                "/unavailable" => ("503 Service Unavailable", "<title>down</title>"),
                "/slow" => ("429 Too Many Requests", r#"{"retry":false}"#),
                _ => ("404 Not Found", ""),
            };
            let _ = write!(
                stream,
                "HTTP/1.1 {status}\r\nContent-Type: text/html;charset=utf-8\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
        }
    });
    let page = Browser::launch()?;
    page.open(&format!("{base}/one"))?;
    page.wait_title("One", 1000)?;
    let before = page.last_nav()?;
    assert_eq!(before.phase, LoadPhase::Complete);
    assert_eq!(before.status, Some(200));
    page.drain_events()?;
    page.open(&format!("{base}/redirect"))?;
    page.wait_url("/two", 1000)?;
    let nav = page.last_nav()?;
    assert_eq!(nav.url.as_deref(), Some(format!("{base}/two").as_str()));
    assert_eq!(nav.completed_loads, before.completed_loads + 1);
    assert_eq!(nav.status, Some(200));
    assert!(nav.history_entries > 1);
    let batch = page.drain_events()?;
    assert_eq!(batch.dropped, 0);
    assert!(
        batch
            .events
            .iter()
            .any(|e| matches!(e, PageEvent::DocumentRequest { .. }))
    );
    assert!(batch.events.contains(&PageEvent::Load {
        phase: LoadPhase::Complete
    }));
    assert!(!page.drain_events()?.events.contains(&PageEvent::Load {
        phase: LoadPhase::Complete
    }));
    page.clear_history()?;
    assert_eq!(page.last_nav()?.history_entries, 1);
    assert_eq!(page.title()?, "Two");
    let response = page.session().get("/slow")?;
    assert_eq!(response.disposition(), NavigationStatus::RateLimited);
    assert_eq!(response.json::<serde_json::Value>()?["retry"], false);
    assert_eq!(page.last_nav()?.completed_loads, nav.completed_loads);
    assert_eq!(page.last_nav()?.status, Some(200));
    page.open(&format!("{base}/blocked"))?;
    let denial = page.last_nav()?;
    assert_eq!(denial.phase, LoadPhase::Complete);
    assert_eq!(denial.disposition(), NavigationStatus::Denied);
    assert_eq!(denial.status, Some(403));
    assert_eq!(page.page_result()?, PageResult::AccessDenied);
    let other = page.new_page()?;
    for (suffix, want) in [
        ("limited", PageResult::RateLimited),
        ("notice", PageResult::Challenge),
        ("missing", PageResult::HttpError),
        ("no-content", PageResult::Empty),
        ("sub", PageResult::Content),
    ] {
        assert_eq!(
            other.open_result(&format!("{base}/{suffix}"))?,
            want,
            "{suffix}"
        );
    }
    assert_eq!(other.last_nav()?.status, Some(200));
    assert_eq!(page.last_nav()?.status, Some(403));
    let handle = other.as_async();
    let first = handle.open_result(&format!("{base}/unavailable"));
    let second = handle.open_result(&format!("{base}/third"));
    assert_eq!(second.block()?, PageResult::Content);
    assert_eq!(first.block()?, PageResult::HttpError);
    assert_eq!(other.last_nav()?.status, Some(201));
    let seen = paths.lock().unwrap();
    for target in [
        "/one",
        "/redirect",
        "/two",
        "/slow",
        "/blocked",
        "/notice",
        "/missing",
        "/no-content",
        "/sub",
        "/child",
        "/limited",
        "/third",
        "/unavailable",
    ] {
        assert_eq!(
            seen.iter().filter(|s| *s == target).count(),
            1,
            "{target}: {seen:?}"
        );
    }
    Ok(())
}
