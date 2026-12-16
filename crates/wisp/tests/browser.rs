//! One process-local fixture, no user profile or external requests.
use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use wisp::{Browser, By, ErrorKind, Result};

fn fixture() -> String {
    let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    std::thread::spawn(move || {
        for mut stream in listener.incoming().flatten() {
            let _ = stream.set_read_timeout(Some(std::time::Duration::from_secs(2)));
            let mut lines = BufReader::new(&stream).lines();
            let Some(Ok(first)) = lines.next() else {
                continue;
            };
            let cookie = lines
                .map_while(|x| x.ok())
                .take_while(|l| !l.is_empty())
                .any(|l| l.to_lowercase().starts_with("cookie:") && l.contains("fixture=ok"));
            let (status, body) = if first.contains(" /data ") {
                if cookie {
                    ("201 Created", "session-ok")
                } else {
                    ("400 Bad Request", "no-cookie")
                }
            } else if first.contains(" /next ") {
                ("200 OK", "<title>next</title><p>other</p>")
            } else {
                (
                    "200 OK",
                    r#"<!doctype html><title>loopback</title>
                <main><h1>Catalog</h1><p hidden>secret</p><p style="display:none">invisible</p>
                <a href="/next">More</a></main>
                <input id="query" placeholder="Name"><button id="ok" onclick="if(event.isTrusted)document.title=document.querySelector('input').value">Apply</button>
                <button disabled>Disabled</button>
                <script>setTimeout(()=>{let e=document.createElement('p');e.id='ready';e.textContent='ready';document.body.appendChild(e)},20)</script>"#,
                )
            };
            let _ = write!(
                stream,
                "HTTP/1.1 {status}\r\nContent-Type: text/html\r\nContent-Length: {}\r\nConnection: close\r\nCache-Control: no-store\r\n\r\n{body}",
                body.len()
            );
        }
    });
    base
}

#[test]
fn public_api() -> Result<()> {
    let url = fixture();
    let browser = Browser::builder()
        .timeout_ms(4000)
        .viewport(900, 600)
        .launch()?;
    browser.open(&url)?;
    browser.wait_selector("#ready", 2000)?;
    assert_eq!(browser.title()?, "loopback");
    assert_eq!(browser.evaluate::<u32>("window.innerWidth")?, 900);
    assert_eq!(
        browser.eval_json("Promise.resolve({amount:3})")?,
        r#"{"amount":3}"#
    );
    assert_eq!(
        browser.eval("Promise.reject('bad')").unwrap_err().kind,
        ErrorKind::Eval
    );
    assert_eq!(
        browser.wait_selector(".missing", 60).unwrap_err().kind,
        ErrorKind::Timeout
    );
    assert_eq!(browser.page_result()?, wisp::PageResult::Content);
    assert_eq!(browser.page_count()?, 1);
    let held = browser.new_page()?;
    let another = held.clone();
    drop(held);
    assert_eq!(browser.page_count()?, 2);
    drop(another);
    assert_eq!(browser.page_count()?, 1);
    let main = browser.find("main");
    assert_eq!(main.find("h1").text()?, "Catalog");
    assert_eq!(main.find("a").attr("href")?.as_deref(), Some("/next"));
    assert_eq!(browser.find_all("a")?[0].text(), "More");
    let doc = browser.document()?;
    let (root, _) = doc
        .children(None)
        .find(|(_, node)| node.role == "main")
        .unwrap();
    assert_eq!(
        doc.children(Some(root))
            .map(|(_, n)| n.role.as_str())
            .collect::<Vec<_>>(),
        ["heading", "link"]
    );
    assert!(
        doc.actions()
            .any(|(_, n)| n.role == "link" && n.parent == Some(root))
    );
    assert!(
        doc.nodes
            .iter()
            .enumerate()
            .all(|(index, node)| node.parent.is_none_or(|p| p < index))
    );
    let encoded = serde_json::to_string(&doc).unwrap();
    let parsed: wisp::Document = serde_json::from_str(&encoded).unwrap();
    assert_eq!(parsed.nodes, doc.nodes);
    assert!(
        doc.markdown.contains("# Catalog") && doc.markdown.contains("[More]("),
        "{doc:?}"
    );
    assert!(!doc.text.contains("secret") && !doc.markdown.contains("invisible"));
    assert!(
        browser
            .actions()?
            .iter()
            .any(|n| n.name == "Apply" && n.rect.width > 0.0)
    );
    assert!(!browser.actions()?.iter().any(|n| n.name == "Disabled"));
    browser.find(By::placeholder("Name")).fill("abc")?;
    browser.find(By::text("Apply")).click()?;
    browser.wait_script("document.title==='abc'", 2000)?;
    let session = browser.session();
    session.set_cookie("fixture=ok; Path=/")?;
    assert!(session.cookies()?.contains("fixture=ok"));
    session.set_storage("key", "value")?;
    let response = session.get("/data")?;
    assert_eq!(
        (response.status, response.body.as_str()),
        (201, "session-ok")
    );
    let other = browser.new_page()?;
    other.as_async().open(&format!("{url}/next")).block()?;
    assert_eq!(other.as_async().title().block()?, "next");
    assert_eq!(other.session().storage("key")?.as_deref(), Some("value"));
    assert_eq!(browser.title()?, "abc");
    assert!(browser.request_count()? > 0);
    other.close()?;
    assert_eq!(other.title().unwrap_err().kind, ErrorKind::Closed);
    Ok(())
}
