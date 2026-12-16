//! Initial navigation, script timing and native Web APIs on a disposable loopback origin.
use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use wisp::{Browser, ErrorKind, PageResult, Result};

const HTML: &str = r#"<!doctype html>
<title>module</title>
<script>
window.first = {length: history.length, referrer: document.referrer};
window.bridgeWrites=0;
const define=Object.defineProperty;
Object.defineProperty=function(obj,key,descriptor) {
  if(obj===window && String(key).startsWith('__wisp_result_')) window.bridgeWrites++;
  return define(obj,key,descriptor);
};
</script>
<main></main>
<script type="module">
try {
  const input = new TextEncoder().encode("abc");
  const hash = await crypto.subtle.digest("SHA-256",input);
  const hex = Array.from(new Uint8Array(hash), x=>x.toString(16).padStart(2,"0")).join("");
  const stream = new Blob([input]).stream()
    .pipeThrough(new CompressionStream("brotli"))
    .pipeThrough(new DecompressionStream("brotli"));
  const message = await new Response(stream).text();
  document.querySelector("main").textContent = message+":"+hex;
  document.title="ready";
} catch(e) { document.title="unsupported"; }
</script>"#;

#[test]
fn initial_page_uses_native_primitives_without_a_synthetic_history_entry() -> Result<()> {
    let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let origin = format!("http://{}", listener.local_addr().unwrap());
    std::thread::spawn(move || {
        for mut stream in listener.incoming().flatten() {
            let _ = stream.set_read_timeout(Some(std::time::Duration::from_secs(3)));
            for line in BufReader::new(&stream).lines().map_while(|line| line.ok()) {
                if line.is_empty() {
                    break;
                }
            }
            let _ = write!(
                stream,
                "HTTP/1.1 200 OK\r\nContent-Type: text/html;charset=utf-8\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n{HTML}",
                HTML.len()
            );
        }
    });
    let page = Browser::launch()?;
    assert_eq!(page.open("invalid").unwrap_err().kind, ErrorKind::Invalid);
    page.open(&format!("{origin}/one"))?;
    page.wait_script("document.title!=='module'", 3000)?;
    assert_eq!(page.title()?, "ready");
    let state = page.last_nav()?;
    assert_eq!(state.status, Some(200));
    assert_eq!(state.completed_loads, 1);
    assert_eq!(
        page.eval_value("window.first")?,
        wisp::json!({"length":1,"referrer":""})
    );
    assert_eq!(page.page_result()?, PageResult::Content);
    assert_eq!(
        page.visible_text()?,
        "abc:ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
    page.wait_selector("main", 500)?;
    page.wait_script("document.querySelector('main')", 500)?;
    assert_eq!(page.evaluate::<u64>("window.bridgeWrites")?, 0);
    // Waiting on a real promise must still settle, including a false predicate.
    page.wait_script("Promise.resolve(true)", 500)?;
    assert_eq!(
        page.wait_script("Promise.resolve(false)", 100)
            .unwrap_err()
            .kind,
        ErrorKind::Timeout
    );
    assert_eq!(page.evaluate::<u32>("await Promise.resolve(17)")?, 17);
    assert!(!page.evaluate::<bool>(
        "Object.getOwnPropertyNames(window).some(k=>k.startsWith('__wisp_result_'))"
    )?);
    page.open(&format!("{origin}/two"))?;
    assert_eq!(page.evaluate::<usize>("window.first.length")?, 2);
    let blank = page.new_page()?;
    assert_eq!(blank.url()?, "about:blank");
    blank.close()?;
    let unopened = page.new_page()?;
    unopened.close()?;
    assert_eq!(unopened.title().unwrap_err().kind, ErrorKind::Closed);
    for i in 0..4 {
        let child = page.new_page()?;
        child.open(&format!("{origin}/new-{i}"))?;
        assert_eq!(child.last_nav()?.status, Some(200));
        assert_eq!(child.evaluate::<usize>("window.first.length")?, 1);
        child.close()?;
    }
    Ok(())
}
