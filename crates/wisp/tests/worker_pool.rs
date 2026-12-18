//! Require two distinct worker processes to progress without sharing a WebView.
use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;
use wisp::{Browser, ErrorKind, PageResult, Result};

#[test]
fn worker_reads_overlap_and_keep_order_and_errors() -> Result<()> {
    let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let gate = Arc::new((Mutex::new(0), Condvar::new()));
    let count = gate.clone();
    std::thread::spawn(move || {
        for mut socket in listener.incoming().flatten() {
            let gate = gate.clone();
            std::thread::spawn(move || {
                socket
                    .set_read_timeout(Some(Duration::from_secs(3)))
                    .unwrap();
                let mut lines = BufReader::new(&socket).lines().map_while(|l| l.ok());
                let Some(request) = lines.next() else { return };
                let path = request.split_whitespace().nth(1).unwrap();
                for line in lines {
                    if line.is_empty() {
                        break;
                    }
                }
                if matches!(path, "/one" | "/two") {
                    let (lock, cv) = &*gate;
                    let mut n = lock.lock().unwrap();
                    *n += 1;
                    cv.notify_all();
                    let (_guard, wait) = cv
                        .wait_timeout_while(n, Duration::from_secs(4), |x| *x < 2)
                        .unwrap();
                    if wait.timed_out() {
                        return;
                    }
                }
                let status = if path == "/denied" {
                    "403 Forbidden"
                } else {
                    "200 OK"
                };
                let body = format!(
                    "<title>{path}</title><button>Save</button><script>if(sessionStorage.used)document.title='stale';sessionStorage.used='yes';</script>"
                );
                let _ = write!(
                    socket,
                    "HTTP/1.1 {status}\r\nContent-Type: text/html\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
            });
        }
    });
    let b = Browser::new()?;
    let worker = env!("CARGO_BIN_EXE_wisp-worker");
    assert!(b.worker_pool(worker, 0).is_err());
    assert!(b.worker_pool(worker, 17).is_err());
    assert!(b.worker_pool("missing-local-worker-for-test", 1).is_err());
    let pool = b.worker_pool(worker, 2)?;
    assert_eq!(pool.worker_count(), 2);
    let results =
        pool.read_many(["one", "two", "denied", "last"].map(|x| format!("{base}/{x}")))?;
    assert_eq!(results[0].as_ref().unwrap().title, "/one");
    assert_eq!(results[1].as_ref().unwrap().title, "/two");
    assert_eq!(
        results[2].as_ref().unwrap_err().outcome(),
        Some(PageResult::AccessDenied)
    );
    assert_eq!(results[3].as_ref().unwrap().title, "/last");
    assert_eq!(*count.0.lock().unwrap(), 2);
    let again = pool.read_many(["not-a-url".to_string(), format!("{base}/again")])?;
    assert_eq!(again[0].as_ref().unwrap_err().kind, ErrorKind::Invalid);
    assert_eq!(
        again[1].as_ref().unwrap().actions().next().unwrap().1.name,
        "Save"
    );
    assert_eq!(b.page_count()?, 1);
    Ok(())
}
