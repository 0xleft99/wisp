//! Native status must belong to the committed query, even when Complete arrives first.
use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use wisp::{Browser, PageResult, Result};

#[test]
fn sequential_reads_require_the_exact_main_response() -> Result<()> {
    let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let seen = Arc::new(Mutex::new(Vec::new()));
    let visits = seen.clone();
    std::thread::spawn(move || {
        for mut socket in listener.incoming().flatten() {
            let visits = visits.clone();
            std::thread::spawn(move || {
                socket
                    .set_read_timeout(Some(Duration::from_secs(3)))
                    .unwrap();
                let mut lines = BufReader::new(&socket).lines().map_while(|l| l.ok());
                let Some(request) = lines.next() else { return };
                for line in lines {
                    if line.is_empty() {
                        break;
                    }
                }
                let Some(i) = request
                    .split_whitespace()
                    .nth(1)
                    .and_then(|s| s.strip_prefix("/doc?i="))
                    .and_then(|s| s.parse::<usize>().ok())
                else {
                    let _ = write!(
                        socket,
                        "HTTP/1.1 204 No Content\r\nConnection: close\r\n\r\n"
                    );
                    return;
                };
                visits.lock().unwrap().push(i);
                let status = match i % 3 {
                    0 => "200 OK",
                    1 => "201 Created",
                    _ => "403 Forbidden",
                };
                let body = format!("<title>page-{i}</title><main>visible-{i}</main>");
                let _ = write!(
                    socket,
                    "HTTP/1.1 {status}\r\nContent-Type: text/html\r\nCache-Control: no-store\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
            });
        }
    });
    let browser = Browser::new()?;
    for i in 0..256 {
        let url = format!("{base}/doc?i={i}");
        let read = browser.open_document(&url, &[])?;
        assert_eq!(read.nav.url.as_deref(), Some(url.as_str()));
        assert_eq!(read.nav.status, Some([200, 201, 403][i % 3]), "step {i}");
        if i % 3 == 2 {
            assert_eq!(read.outcome, PageResult::AccessDenied);
            assert!(read.document.is_none());
        } else {
            let doc = read.document.unwrap();
            assert_eq!(doc.text, format!("visible-{i}"));
            assert_eq!(doc.title, format!("page-{i}"));
        }
    }
    assert_eq!(*seen.lock().unwrap(), (0..256).collect::<Vec<_>>());
    Ok(())
}
