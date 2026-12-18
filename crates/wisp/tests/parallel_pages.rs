//! Correctness before throughput: the server refuses to complete the first
//! navigation until a second WebView has also requested its document.
use std::{
    io::{BufRead, BufReader, Write},
    net::TcpListener,
    sync::{Arc, Condvar, Mutex},
    time::Duration,
};
use wisp::{Browser, ErrorKind, Result};

#[test]
fn independent_navigation_suspension_cancellation_and_order() -> Result<()> {
    let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let origin = format!("http://{}", listener.local_addr().unwrap());
    let gate = Arc::new((Mutex::new(0), Condvar::new()));
    let count = gate.clone();
    std::thread::spawn(move || {
        for mut stream in listener.incoming().flatten() {
            let gate = gate.clone();
            std::thread::spawn(move || {
                stream
                    .set_read_timeout(Some(Duration::from_secs(4)))
                    .unwrap();
                let mut lines = BufReader::new(&stream).lines().map_while(|l| l.ok());
                let Some(request) = lines.next() else { return };
                for line in lines {
                    if line.is_empty() {
                        break;
                    }
                }
                let path = request.split_whitespace().nth(1).unwrap();
                let mut title = path.trim_start_matches('/');
                if matches!(path, "/a" | "/b") {
                    let (lock, event) = &*gate;
                    let mut used = lock.lock().unwrap();
                    *used += 1;
                    event.notify_all();
                    if event
                        .wait_timeout_while(used, Duration::from_secs(3), |n| *n < 2)
                        .unwrap()
                        .1
                        .timed_out()
                    {
                        title = "sequential";
                    }
                }
                let page = format!(
                    r#"<!doctype html><title>{title}</title>
                  <main><h2>Heading</h2><article><p>one</p><button><span>Go</span></button></article>
                  <button disabled>disabled</button><section hidden><a href="/">never</a></section>
                  <a href="/item">More</a></main>
                  <script>setTimeout(()=>{{const e=document.createElement('span');e.id='ready';e.textContent='ready';document.body.appendChild(e)}},60)</script>"#
                );
                let _ = write!(
                    stream,
                    "HTTP/1.1 200 OK\r\nCache-Control: no-store\r\nContent-Type: text/html\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{page}",
                    page.len()
                );
            });
        }
    });
    let b = Browser::builder().timeout_secs(8).launch()?;
    let a = b.new_page()?;
    let c = b.new_page()?;
    let aa = a.as_async();
    let cc = c.as_async();
    let first = aa.read_when(&format!("{origin}/a"), ["ready"]);
    let ordered = aa.title();
    let second = cc.read_when(&format!("{origin}/b"), ["ready"]);
    assert_eq!(ordered.block()?, "a");
    let doc = first.block()?;
    assert_eq!(doc.title, "a");
    assert_eq!(second.block()?.title, "b");
    assert_eq!(*count.0.lock().unwrap(), 2);
    assert_eq!(
        a.actions()?,
        doc.actions().map(|(_, n)| n.clone()).collect::<Vec<_>>()
    );
    let stuck = aa.evaluate::<()>("new Promise(()=>{})");
    let timeout = aa.wait().timeout_ms(150).visible("#ready");
    assert_eq!(cc.title().block()?, "b");
    assert_eq!(timeout.block().unwrap_err().kind, ErrorKind::Timeout);
    drop(stuck);
    assert_eq!(a.title()?, "a");
    let wait = aa.wait().visible("#absent");
    assert_eq!(c.title()?, "b");
    drop(wait);
    assert!(!a.evaluate::<bool>(
        "Object.getOwnPropertyNames(window).some(k=>k.startsWith('__wisp_result_'))"
    )?);
    let slow = aa.evaluate::<u32>("new Promise(r=>setTimeout(()=>r(72),500))");
    cc.wait().timeout_ms(200).title("b").block()?;
    assert_eq!(slow.block()?, 72);
    let pending = aa.wait().timeout_ms(1200).visible("#delayed");
    let later = cc.evaluate::<u32>("21*2");
    assert_eq!(later.block()?, 42);
    drop(pending);
    a.close()?;
    c.close()?;
    assert_eq!(b.page_count()?, 1);
    let urls = (0..16).map(|i| format!("{origin}/page-{i}"));
    let ordered = b
        .batch(urls)
        .concurrency(4)
        .run(|page, url| Ok(page.read(url)?.title))?;
    for (i, v) in ordered.into_iter().enumerate() {
        assert_eq!(v?, format!("page-{i}"));
    }
    assert_eq!(b.page_count()?, 1);
    Ok(())
}
