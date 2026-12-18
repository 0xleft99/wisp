//! Synthetic loopback-only browser acceptance. No external URLs or image output.
use std::{
    io::{BufRead, BufReader, Write},
    net::{TcpListener, TcpStream},
    thread,
    time::{Duration, Instant},
};
use url::Url;
use wisp_servo::JSValue;
use wisp_servo::{Host, Result, Tab};

fn respond(mut stream: TcpStream) -> std::io::Result<()> {
    stream.set_read_timeout(Some(Duration::from_secs(2)))?;
    let mut reader = BufReader::new(&stream);
    let mut line = String::new();
    reader.read_line(&mut line)?;
    let number = line
        .split_whitespace()
        .nth(1)
        .and_then(|s| s.strip_prefix('/'))
        .and_then(|s| s.parse::<usize>().ok())
        .unwrap_or_default();
    loop {
        line.clear();
        if reader.read_line(&mut line)? == 0 || line == "\r\n" {
            break;
        }
    }
    let html = format!(
        r#"<!doctype html><meta charset=utf-8><title>page-{number}</title>
    <input id="field" style="position:absolute;left:10px;top:10px;width:200px;height:50px">
    <p id="result" hidden>{number}</p>
    <script>
    window.events=[];
    for (const kind of ["click","keydown","input"]) document.querySelector('#field')
       .addEventListener(kind,e=>{{if(e.isTrusted) events.push(kind)}});
    Promise.resolve(42).then(v=>window.answer=v);
    </script>"#
    );
    write!(
        stream,
        "HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n{}",
        html.len(),
        html
    )
}
fn deadline() -> Instant {
    Instant::now() + Duration::from_secs(15)
}
fn expect(host: &Host, tab: &Tab, expr: &str) -> Result<()> {
    let end = deadline();
    loop {
        let value = tab.eval(host, end, expr)?;
        if value == JSValue::Boolean(true) {
            return Ok(());
        }
        if Instant::now() >= end {
            return Err(format!("predicate: {expr}, got {value:?}"));
        }
        host.park(Duration::from_millis(15));
    }
}
fn probe(base: Url, count: usize, clear_every: usize) -> Result<()> {
    let start = Instant::now();
    let host = Host::start()?;
    let tab = host.tab(base.clone())?;
    tab.until(&host, deadline(), "initial navigation", || {
        (tab.completed() > 0 && tab.frames() > 0).then_some(())
    })?;
    println!("first_frame_and_load_ms={}", start.elapsed().as_millis());
    expect(
        &host,
        &tab,
        "document.title==='page-0' && window.answer===42 && document.querySelector('#result').textContent==='0'",
    )?;
    let direct = tab.eval(&host, deadline(), "Promise.resolve(42)");
    println!("promise_microtask=ok direct_promise={direct:?}");
    assert_eq!(
        tab.json(
            &host,
            deadline(),
            "new Promise(r=>setTimeout(()=>r(42),15))"
        )?,
        42
    );
    assert!(
        tab.json(&host, deadline(), "Promise.reject('denied')")
            .unwrap_err()
            .contains("denied")
    );
    assert!(
        tab.json(
            &host,
            Instant::now() + Duration::from_millis(80),
            "new Promise(()=>{})"
        )
        .unwrap_err()
        .contains("timeout")
    );
    assert_eq!(tab.json(&host, deadline(), "Promise.resolve(7)")?, 7);
    println!("promise_resolve_reject_timeout_recovery=ok");
    expect(
        &host,
        &tab,
        "document.elementFromPoint(40,30)?.id==='field'",
    )?;
    tab.click(40., 30.);
    expect(
        &host,
        &tab,
        "events.includes('click') && document.activeElement.id==='field'",
    )?;
    tab.type_char('k');
    expect(
        &host,
        &tab,
        "events.includes('keydown') && events.includes('input') && document.querySelector('#field').value==='k'",
    )?;
    expect(
        &host,
        &tab,
        "document.cookie='probe=ok; Path=/'; localStorage.probe='one'; sessionStorage.probe='two'; true",
    )?;
    println!("trusted_mouse_keyboard_input=ok");
    for i in 1..=count {
        let prev = tab.completed();
        tab.load(base.join(&i.to_string()).unwrap());
        tab.until(&host, deadline(), "navigation", || {
            (tab.completed() > prev).then_some(())
        })?;
        expect(
            &host,
            &tab,
            &format!(
                "document.title==='page-{i}' && document.querySelector('#result').textContent==='{i}' && document.cookie.includes('probe=ok') && localStorage.probe==='one' && sessionStorage.probe==='two'"
            ),
        )?;
        if clear_every != 0 && i % clear_every == 0 {
            tab.clear_history(&host, deadline())?;
            assert_eq!(tab.navigation().history_entries, 1);
        }
        if i % 25 == 0 || i == count {
            println!(
                "navigation={i} elapsed_ms={} resources={} history={}",
                start.elapsed().as_millis(),
                tab.requests(),
                tab.navigation().history_entries
            );
        }
    }
    let second = host.tab(base.join("42").unwrap())?;
    second.until(&host, deadline(), "second page", || {
        (second.completed() > 0).then_some(())
    })?;
    expect(
        &host,
        &second,
        "document.title==='page-42' && localStorage.probe==='one' && sessionStorage.probe===undefined",
    )?;
    drop(second);
    expect(&host, &tab, &format!("document.title==='page-{count}'"))?;
    println!("multi_page_and_storage=ok");
    drop(tab);
    host.spin()?;
    drop(host);
    println!("shutdown=ok");
    Ok(())
}
fn main() -> Result<()> {
    let count = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "1".into())
        .parse::<usize>()
        .map_err(|e| e.to_string())?;
    if !(1..=10000).contains(&count) {
        return Err("count must be 1..10000".into());
    }
    let clear_every = std::env::args()
        .nth(2)
        .as_deref()
        .unwrap_or("0")
        .parse::<usize>()
        .map_err(|e| e.to_string())?;
    println!("clear_history_every={clear_every}");
    let listener = TcpListener::bind(("127.0.0.1", 0)).map_err(|e| e.to_string())?;
    let addr = listener.local_addr().unwrap();
    let base = Url::parse(&format!("http://{addr}/")).unwrap();
    let (stop, rx) = std::sync::mpsc::channel();
    let server = thread::spawn(move || {
        for client in listener.incoming().flatten() {
            if rx.try_recv().is_ok() {
                break;
            }
            let _ = respond(client);
        }
    });
    let result = probe(base, count, clear_every);
    let _ = stop.send(());
    let _ = TcpStream::connect(addr);
    server.join().map_err(|_| "loopback server panicked")?;
    result
}
