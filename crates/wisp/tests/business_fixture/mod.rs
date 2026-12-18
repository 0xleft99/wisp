use std::{
    io::{BufRead, BufReader, Read, Write},
    net::{TcpListener, TcpStream},
    time::Duration,
};
use wisp::{Extract, json};

const HTML: &str = r#"<!doctype html><meta charset=utf-8><title>catalog</title>
<main>
<form><input id="q" placeholder="keyword"><input id="name" type="email"><input type="password"><input type="tel">
<button type="button" onclick="document.title='done'">Search</button></form>
<input id="c" type="checkbox" checked><button disabled>disabled</button>
<p hidden id="hidden">hidden test</p>
<section class="product"><h2>Alpha</h2><a href="/one">More</a><b>3</b></section>
<section class="product"><h2>Beta</h2><b>7</b></section>
<div id="shadow"></div>
<iframe id="frame" src="/frame"></iframe>
</main><script>
document.getElementById('shadow').attachShadow({mode:'open'}).innerHTML='<button onclick="document.title=\'shadow\'">Nested</button>';
</script>"#;
fn serve(mut stream: TcpStream) {
    stream
        .set_read_timeout(Some(Duration::from_secs(4)))
        .unwrap();
    let mut reader = BufReader::new(&stream);
    let mut line = String::new();
    if reader.read_line(&mut line).is_err() {
        return;
    }
    let mut parts = line.split_whitespace();
    let (Some(method), Some(path)) = (parts.next(), parts.next()) else {
        return;
    };
    let mut len = 0;
    let mut tag = String::new();
    let mut mime = String::new();
    for h in reader.by_ref().lines().map_while(|s| s.ok()) {
        if h.is_empty() {
            break;
        }
        if let Some((k, v)) = h.split_once(':') {
            match k.to_ascii_lowercase().as_str() {
                "content-length" => len = v.trim().parse().unwrap(),
                "x-test" => tag = v.trim().into(),
                "content-type" => mime = v.trim().into(),
                _ => {}
            }
        }
    }
    let mut bytes = vec![0; len];
    if reader.read_exact(&mut bytes).is_err() {
        return;
    }
    let (code,body)=match path{
        "/deny"=>("403 Forbidden","denied".to_owned()),
        "/limit"=>("429 Too Many Requests","rate".to_owned()),
        "/frame"=>("200 OK","<button onclick=\"parent.document.title='frame'\">Frame</button>".into()),
        s if s.starts_with("/api")=>("200 OK",json!({"method":method,"path":path,"body":String::from_utf8_lossy(&bytes),"tag":tag,"mime":mime}).to_string()),
        _=>("200 OK",HTML.to_string()),
    };
    let _ = write!(
        stream,
        "HTTP/1.1 {code}\r\nContent-Type: text/html; charset=utf-8\r\nConnection: close\r\nContent-Length: {}\r\nCache-Control: no-store\r\n\r\n{body}",
        body.len()
    );
}
pub fn fixture() -> String {
    let l = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let origin = format!("http://{}", l.local_addr().unwrap());
    std::thread::spawn(move || {
        for stream in l.incoming().flatten() {
            std::thread::spawn(move || serve(stream));
        }
    });
    origin
}

#[derive(Debug, Extract)]
#[wisp(selector = ".product")]
pub struct Product {
    #[wisp(text = "h2")]
    pub name: String,
    #[wisp(selector = "a", attr = "href")]
    pub link: Option<String>,
    #[wisp(text = "b")]
    pub count: u32,
}
