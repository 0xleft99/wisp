//! Hold a page-initiated replacement between the request and the response.
use std::{
    io::{BufRead, BufReader, Write},
    net::TcpListener,
    sync::mpsc,
    time::Duration,
};
use wisp::{Browser, ErrorKind, Result};

const MODES: [&str; 6] = ["poll", "idle", "once", "getter", "promise", "click"];
const LIMIT: Duration = Duration::from_secs(4);

#[test]
fn polling_does_not_run_in_a_replacing_document() -> Result<()> {
    let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let (requested, pending) = mpsc::channel();
    let (release, resume) = mpsc::channel();
    std::thread::spawn(move || {
        let mut visits = std::collections::HashMap::new();
        for mut stream in listener.incoming().flatten() {
            stream.set_read_timeout(Some(LIMIT)).unwrap();
            let mut lines = BufReader::new(&stream).lines();
            let Some(Ok(first)) = lines.next() else {
                continue;
            };
            let path = first.split_whitespace().nth(1).unwrap();
            for line in lines.map_while(|l| l.ok()) {
                if line.is_empty() {
                    break;
                }
            }
            if !MODES.contains(&path.trim_start_matches('/')) {
                let _ = write!(
                    stream,
                    "HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                );
                continue;
            }
            let count = visits.entry(path.to_owned()).or_insert(0);
            *count += 1;
            let body = match (path, *count) {
                ("/click", 1) => {
                    r#"<title>old</title><button onclick="if(event.isTrusted)location.replace(location.href)">Continue</button>"#
                }
                ("/promise", 1) => "<title>old</title>",
                (_, 1) => {
                    r#"<title>old</title><script>
                    addEventListener("load",()=>setTimeout(()=>location.replace(location.href),250))
                    </script>"#
                }
                (_, 2) => {
                    requested.send(path.to_owned()).unwrap();
                    if resume.recv_timeout(LIMIT).is_err() {
                        return;
                    }
                    "<title>new</title><main>replacement</main>"
                }
                _ => "<title>unexpected replay</title>",
            };
            let _ = write!(
                stream,
                "HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nCache-Control: no-store\r\nConnection: close\r\nContent-Length: {}\r\n\r\n{body}",
                body.len()
            );
        }
    });
    let browser = Browser::builder().timeout(LIMIT).launch()?;
    for mode in MODES {
        let page = browser.new_page()?;
        page.open(&format!("{base}/{mode}"))?;
        match mode {
            "once" => assert_eq!(page.title()?, "old"),
            "getter" => page.evaluate::<()>(
                "void Object.defineProperty(window,'fixtureValue',{get(){return 42}})",
            )?,
            "click" => page.click("button")?,
            "promise" => {
                let error = page
                    .evaluate::<String>(
                        "new Promise(()=>setTimeout(()=>location.replace(location.href),20))",
                    )
                    .unwrap_err();
                assert_eq!(error.kind, ErrorKind::Navigate, "{error}");
            }
            _ => {}
        }
        assert_eq!(pending.recv_timeout(LIMIT).unwrap(), format!("/{mode}"));
        if mode == "poll" {
            assert_eq!(page.last_nav()?.document_requests, 2);
            assert_eq!(
                page.wait_title("old", 60).unwrap_err().kind,
                ErrorKind::Timeout
            );
            for _ in 0..3 {
                let result = page.evaluate::<String>("document.title");
                assert!(
                    matches!(&result, Err(e) if e.kind == ErrorKind::Navigate),
                    "{result:?}"
                );
                std::thread::sleep(Duration::from_millis(250));
            }
        }
        release.send(()).unwrap();
        page.wait_title("new", 3000)?;
        let nav = page.last_nav()?;
        assert_eq!(
            (nav.document_requests, nav.completed_loads),
            (2, 2),
            "{mode}"
        );
        assert_eq!(nav.status, Some(200));
        assert_eq!(page.title()?, "new");
        eprintln!("{mode}: requests=2 loads=2 status=200 title=new");
    }
    Ok(())
}
