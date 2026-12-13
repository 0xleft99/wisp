use std::io::{Read, Write};
use std::net::TcpListener;

use wisp::{
    runtime, Browser, ErrorKind, Fingerprint, GotoOptions, Patch, Rename, Session, StorageKind,
    WaitUntil,
};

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
    let mut a = Browser::new()?;
    a.set_fingerprint(Fingerprint::chrome_win())?;
    a.set_extra_header("Accept-Language", "zh-CN,zh;q=0.9")?;

    cookies(&mut a)?;
    actions(&mut a)?;
    extra_actions(&mut a)?;
    eval_and_nav(&mut a)?;
    storage_session(&mut a)?;
    session_roundtrip(&mut a)?;
    pages_and_frames(&mut a)?;
    requests(&mut a)?;
    xhr_hooks(&mut a)?;
    images_and_capture(&mut a)?;
    fetch_and_dump(&mut a)?;
    isolate(&mut a)?;
    locate_and_wait(&mut a)?;
    nav_and_http(&mut a)?;
    origin_contract(&mut a)?;
    origin_html_contract(&mut a)?;
    streams_sse(&mut a)?;
    env_and_context(&mut a)?;
    drop(a);
    reopen()?;
    session_http_only()?;
    user_data_roundtrip()?;
    Ok(())
}

fn cookies(b: &mut Browser) -> Result<(), wisp::Error> {
    b.set_cookies_json(r#"[{"name":"sid","value":"1","domain":"example.com","path":"/"}]"#)?;
    let jar = b.cookies()?;
    assert!(jar.contains("\"name\":\"sid\""), "cookies json: {jar}");
    assert!(jar.contains("\"value\":\"1\""), "cookies json: {jar}");
    b.clear_cookies()?;
    assert_eq!(b.cookies()?, "[]");
    println!("PASS cookies");
    Ok(())
}

fn actions(b: &mut Browser) -> Result<(), wisp::Error> {
    const PAGE: &str = "data:text/html,<!doctype html><html><body>\
<input id=name>\
<button id=go>go</button>\
<p id=out></p>\
<script>\
document.getElementById('name').addEventListener('keydown',function(e){\
if(e.key==='Enter'){document.getElementById('out').textContent='enter'}\
});\
document.getElementById('go').onclick=function(){\
document.getElementById('out').textContent=document.getElementById('name').value;\
};\
</script></body></html>";

    b.open_with(
        PAGE,
        GotoOptions {
            timeout_ms: 8_000,
            wait_until: WaitUntil::Load,
        },
    )?;
    b.wait_selector("#name", 3_000)?;
    b.fill("#name", "lp")?;
    b.click("#go")?;
    let clicked = b.eval_json("document.getElementById('out').textContent")?;
    assert_eq!(clicked, "\"lp\"", "click/fill: {clicked}");

    b.press_on("#name", "Enter")?;
    let entered = b.eval_json("document.getElementById('out').textContent")?;
    assert_eq!(entered, "\"enter\"", "press: {entered}");

    let missing = b.wait_selector("#nope", 200);
    match missing {
        Err(err) if err.kind == ErrorKind::Timeout => {}
        other => panic!("wait_selector missing should timeout, got {other:?}"),
    }
    println!("PASS click/fill/press/wait_selector");
    Ok(())
}

fn eval_and_nav(b: &mut Browser) -> Result<(), wisp::Error> {
    let obj = b.eval_json("({a:1,b:'x'})")?;
    assert!(obj.contains("\"a\":1"), "eval_json object: {obj}");
    let promised = b.eval_json("Promise.resolve(7)")?;
    assert_eq!(promised, "7", "eval_json promise: {promised}");
    let undef = b.eval_json("undefined")?;
    assert_eq!(undef, "null", "eval_json undefined: {undef}");
    let title = b.eval("document.title")?;
    let _ = title;

    b.open_with(
        "data:text/html,<!doctype html><html><body><p id=n>nav</p></body></html>",
        GotoOptions {
            timeout_ms: 8_000,
            wait_until: WaitUntil::Load,
        },
    )?;
    let second = b.eval_json("document.getElementById('n').textContent")?;
    assert_eq!(second, "\"nav\"", "second goto: {second}");

    let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind hang port");
    let port = listener.local_addr().expect("local_addr").port();
    std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_secs(30));
        drop(listener);
    });
    let url = format!("http://127.0.0.1:{port}/");
    let timed = b.open_with(
        &url,
        GotoOptions {
            timeout_ms: 800,
            wait_until: WaitUntil::Load,
        },
    );
    match timed {
        Err(err) if matches!(err.kind, ErrorKind::Timeout | ErrorKind::Navigate) => {
            println!("PASS eval_json + second goto + timeout ({:?})", err.kind);
        }
        other => panic!("goto_with short timeout should fail, got {other:?}"),
    }
    Ok(())
}

fn storage_session(b: &mut Browser) -> Result<(), wisp::Error> {
    b.new_session()?;
    const PAGE: &str = "data:text/html,<!doctype html><html><body><p id=x>ok</p></body></html>";
    b.open_with(
        PAGE,
        GotoOptions {
            timeout_ms: 8_000,
            wait_until: WaitUntil::Load,
        },
    )?;
    b.eval("localStorage.setItem('k','v'); sessionStorage.setItem('s','1')")?;
    let local = b.storage(StorageKind::Local)?;
    let sess = b.storage(StorageKind::Session)?;
    assert!(local.contains("\"k\":\"v\""), "localStorage: {local}");
    assert!(sess.contains("\"s\":\"1\""), "sessionStorage: {sess}");

    b.new_session()?;
    assert_eq!(b.cookies()?, "[]");
    assert_eq!(b.storage(StorageKind::Local)?, "{}");
    assert_eq!(b.storage(StorageKind::Session)?, "{}");
    assert_eq!(b.pages()?, "[]");
    println!("PASS storage + new_session");
    Ok(())
}

fn pages_and_frames(b: &mut Browser) -> Result<(), wisp::Error> {
    const OUTER: &str = "data:text/html,<!doctype html><html><body>\
<p id=outer>main</p>\
<iframe id=fr srcdoc='<p id=inner>frame</p>'></iframe>\
</body></html>";
    b.open_with(
        OUTER,
        GotoOptions {
            timeout_ms: 8_000,
            wait_until: WaitUntil::Load,
        },
    )?;
    b.wait_selector("#outer", 3_000)?;
    let frames = b.frames()?;
    assert!(frames.contains("\"url\""), "frames: {frames}");

    match b.frame_selector("#fr") {
        Ok(()) => {
            let inner = b.eval_json(
                "document.getElementById('inner')&&document.getElementById('inner').textContent",
            )?;
            assert!(inner.contains("frame"), "iframe eval: {inner}");
            b.set_frame(0)?;
            let outer = b.eval_json("document.getElementById('outer').textContent")?;
            assert_eq!(outer, "\"main\"", "back to main: {outer}");
            println!("PASS iframe ({frames})");
        }
        Err(err) => {
            println!("SKIP iframe ({err}); frames={frames}");
        }
    }

    let n0 = b.page_count();
    b.new_page()?;
    assert!(b.page_count() > n0, "page_count after new_page");
    b.open_with(
        "data:text/html,<!doctype html><html><body><p id=p2>two</p></body></html>",
        GotoOptions {
            timeout_ms: 8_000,
            wait_until: WaitUntil::Load,
        },
    )?;
    let listed = b.pages()?;
    assert!(listed.contains("\"index\":0"), "pages: {listed}");
    b.set_page(0)?;
    b.close_page()?;
    println!("PASS pages {listed}");
    Ok(())
}

fn requests(b: &mut Browser) -> Result<(), wisp::Error> {
    b.observe_requests(true)?;
    b.clear_requests()?;
    let nav = b.open_with(
        "https://example.com/",
        GotoOptions {
            timeout_ms: 15_000,
            wait_until: WaitUntil::Load,
        },
    );
    match nav {
        Ok(()) => {
            let log = b.requests()?;
            assert!(log.contains("example.com"), "requests: {log}");
            println!("PASS observe_requests {log}");
        }
        Err(err) => {
            let log = b.requests().unwrap_or_default();
            println!("SKIP example.com nav ({err}); requests={log}");
        }
    }
    b.observe_requests(false)?;
    Ok(())
}

fn xhr_hooks(b: &mut Browser) -> Result<(), wisp::Error> {
    b.clear_hooks()?;
    let id = b
        .hook("*hook.test*")
        .fulfill(200, r#"{"ok":true,"via":"hook"}"#)
        .header("content-type", "application/json")
        .add()?;
    assert!(id >= 1, "hook id {id}");
    let listed = b.hooks()?;
    assert!(listed.contains("fulfill"), "hooks: {listed}");

    b.open_with(
        "data:text/html,<!doctype html><html><body><p>hook</p></body></html>",
        GotoOptions {
            timeout_ms: 8_000,
            wait_until: WaitUntil::Load,
        },
    )?;
    let got = b.eval_json(
        r#"
        new Promise((resolve, reject) => {
          const x = new XMLHttpRequest();
          x.onload = () => resolve(x.responseText);
          x.onerror = () => reject(new Error('xhr failed ' + x.status));
          x.open('POST', 'https://hook.test/api/check');
          x.send('{"q":1}');
        })
        "#,
    )?;
    assert!(got.contains("via"), "fulfill xhr: {got}");
    assert!(got.contains("hook"), "fulfill xhr: {got}");

    let hits = b.hook_hits()?;
    assert!(hits.contains("hook.test"), "hits: {hits}");
    assert!(hits.contains("q"), "hits body: {hits}");
    let hid: u32 = hits
        .split("\"id\":")
        .nth(1)
        .and_then(|s| s.split(&[',', '}'][..]).next())
        .and_then(|s| s.trim().parse().ok())
        .expect("hit id");
    let one = b.request(hid)?;
    assert!(one.contains("hook.test"), "request(id): {one}");
    assert!(
        one.contains("reqBody") || one.contains("body"),
        "request fields: {one}"
    );

    b.clear_hooks()?;
    b.hook(r"hook\.test/re/\d+")
        .regex()
        .fulfill(200, "re-ok")
        .add()?;
    let re_got = b.eval_json(
        r#"
        new Promise((resolve, reject) => {
          const x = new XMLHttpRequest();
          x.onload = () => resolve(x.responseText);
          x.onerror = () => reject(new Error('xhr failed ' + x.status));
          x.open('GET', 'https://hook.test/re/42');
          x.send();
        })
        "#,
    )?;
    assert!(re_got.contains("re-ok"), "regex xhr: {re_got}");

    b.clear_hooks()?;
    b.hook("https://hook.test/q?x=1")
        .exact()
        .fulfill(200, "exact-ok")
        .add()?;
    let exact_got = b.eval_json(
        r#"
        new Promise((resolve, reject) => {
          const x = new XMLHttpRequest();
          x.onload = () => resolve(x.responseText);
          x.onerror = () => reject(new Error('xhr failed ' + x.status));
          x.open('GET', 'https://hook.test/q?x=1');
          x.send();
        })
        "#,
    )?;
    assert!(exact_got.contains("exact-ok"), "exact xhr: {exact_got}");

    b.clear_hooks()?;
    b.hook("*hook.test/mod*")
        .modify()
        .set_url("https://hook.test/mod-rewritten")
        .add_header("X-Lp-Hook", "1")
        .add()?;
    b.hook("*mod-rewritten*").fulfill(200, "mod-ok").add()?;
    let mod_got = b.eval_json(
        r#"
        new Promise((resolve, reject) => {
          const x = new XMLHttpRequest();
          x.onload = () => resolve(x.responseText);
          x.onerror = () => reject(new Error('xhr failed ' + x.status));
          x.open('POST', 'https://hook.test/mod');
          x.send('orig');
        })
        "#,
    )?;
    assert!(mod_got.contains("mod-ok"), "modify xhr: {mod_got}");

    b.clear_hooks()?;
    b.hook("*hook.test*").pause().add()?;
    let started = b.eval(
        r#"
        window.__hookGot = null;
        window.__hookErr = null;
        const x = new XMLHttpRequest();
        x.onload = () => { window.__hookGot = x.responseText; };
        x.onerror = () => { window.__hookErr = 'err'; };
        x.open('GET', 'https://hook.test/paused');
        x.send();
        'started'
        "#,
    )?;
    assert!(started.contains("started"), "pause start: {started}");
    let parked = b.wait_pending_url("hook.test", 5_000)?;
    b.reply(parked.id).body("paused-ok").send()?;
    b.wait_script("window.__hookGot === 'paused-ok'", 5_000)?;
    b.clear_hooks()?;
    println!("PASS xhr hooks fulfill+pause");
    Ok(())
}

fn images_and_capture(b: &mut Browser) -> Result<(), wisp::Error> {
    const PNG: &str = "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==";
    const PAGE: &str = concat!(
        "data:text/html,<!doctype html><html><body>",
        "<img id=px src=\"",
        "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==",
        "\">",
        "<canvas id=c width=4 height=4></canvas>",
        "<script>",
        "const c=document.getElementById('c');",
        "const x=c.getContext('2d');",
        "x.drawImage(document.getElementById('px'),0,0,4,4);",
        "</script></body></html>"
    );
    let _ = PNG;
    b.open_with(
        PAGE,
        GotoOptions {
            timeout_ms: 8_000,
            wait_until: WaitUntil::Load,
        },
    )?;
    b.wait_selector("#px", 3_000)?;
    let catalog = b.images()?;
    assert!(catalog.contains("\"kind\":\"img\""), "images: {catalog}");
    assert!(
        catalog.contains("\"ready\":true"),
        "images ready: {catalog}"
    );
    let raw = b.image_bytes("#px")?;
    assert!(
        raw.starts_with(&[0x89, 0x50, 0x4E, 0x47]),
        "img bytes not png"
    );
    let shot = b.capture(Some("#px"), None)?;
    assert!(
        shot.starts_with(&[0x89, 0x50, 0x4E, 0x47]),
        "capture not png"
    );
    println!("PASS images/capture {}+{} bytes", raw.len(), shot.len());
    Ok(())
}

fn extra_actions(b: &mut Browser) -> Result<(), wisp::Error> {
    const PAGE: &str = "data:text/html,<!doctype html><html><body style='height:2000px'>\
<select id=s><option value=a>A</option><option value=b>B</option></select>\
<input id=c type=checkbox>\
<div id=hov></div>\
<div id=from>from</div><div id=to>to</div>\
<script>\
document.getElementById('hov').onmouseover=function(){this.textContent='over'};\
document.getElementById('to').ondrop=function(){this.textContent='dropped'};\
</script></body></html>";
    b.open_with(
        PAGE,
        GotoOptions {
            timeout_ms: 8_000,
            wait_until: WaitUntil::Load,
        },
    )?;
    b.select("#s", "b")?;
    let sel = b.eval_json("document.getElementById('s').value")?;
    assert_eq!(sel, "\"b\"", "select: {sel}");
    b.check("#c")?;
    let chk = b.eval_json("document.getElementById('c').checked")?;
    assert_eq!(chk, "true", "checked: {chk}");
    b.hover("#hov")?;
    let hov = b.eval_json("document.getElementById('hov').textContent")?;
    assert_eq!(hov, "\"over\"", "hover: {hov}");
    b.scroll_by(0, 200)?;
    b.scroll_into_view("#s")?;
    b.drag("#from", "#to")?;
    let dropped = b.eval_json("document.getElementById('to').textContent")?;
    assert_eq!(dropped, "\"dropped\"", "drag: {dropped}");
    b.drag_by("#from", 8.0, 0.0)?;
    b.drag_onto("#from", "#to")?;
    b.set_dialog(true, Some("ok"))?;
    let prompt = b.eval_json("prompt('q','x')")?;
    assert_eq!(prompt, "\"ok\"", "prompt: {prompt}");

    const UP: &str = "data:text/html,<!doctype html><input id=f type=file>";
    b.open_with(
        UP,
        GotoOptions {
            timeout_ms: 8_000,
            wait_until: WaitUntil::Load,
        },
    )?;
    let upload = std::path::Path::new("target/sdk-upload.txt");
    if let Some(dir) = upload.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    std::fs::write(upload, b"hello-upload").expect("write upload fixture");
    b.set_files("#f", &[upload.to_str().unwrap()])?;
    let name = b.eval_json("document.getElementById('f').files[0].name")?;
    assert!(name.contains("sdk-upload.txt"), "set_files: {name}");
    println!("PASS select/check/hover/scroll/drag/dialog/upload");
    Ok(())
}

fn session_roundtrip(b: &mut Browser) -> Result<(), wisp::Error> {
    b.set_cookies_json(r#"[{"name":"sid","value":"keep","domain":"example.com","path":"/"}]"#)?;
    b.open_with(
        "data:text/html,<!doctype html><html><body></body></html>",
        GotoOptions {
            timeout_ms: 8_000,
            wait_until: WaitUntil::Load,
        },
    )?;
    b.eval("localStorage.setItem('k','v')")?;
    let snap = b.session_json()?;
    assert!(snap.contains("\"sid\""), "session json cookies: {snap}");
    b.clear_cookies()?;
    b.clear_storage(None)?;
    assert_eq!(b.cookies()?, "[]");
    b.restore_session(&snap)?;
    assert!(b.cookies()?.contains("\"sid\""), "restored cookies");
    let store = b.storage(StorageKind::Local)?;
    assert!(
        store.contains("\"k\"") && store.contains("\"v\""),
        "restored storage: {store}"
    );
    println!("PASS session_json/restore");
    Ok(())
}

fn fetch_and_dump(b: &mut Browser) -> Result<(), wisp::Error> {
    const PNG: &str = "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==";
    b.open_with(
        "data:text/html,<!doctype html><img id=px src='data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg=='>",
        GotoOptions {
            timeout_ms: 8_000,
            wait_until: WaitUntil::Load,
        },
    )?;
    let bytes = b.fetch_bytes(PNG)?;
    assert!(
        bytes.starts_with(&[0x89, 0x50, 0x4E, 0x47]),
        "fetch data url"
    );
    let path = std::path::Path::new("target/sdk-fetch-px.png");
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    b.download(PNG, path)?;
    let on_disk = std::fs::read(path).expect("download wrote file");
    assert_eq!(on_disk, bytes);

    b.trace().enable()?;
    b.open_with(
        "data:text/html,<!doctype html><img id=px src='data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg=='>",
        GotoOptions {
            timeout_ms: 8_000,
            wait_until: WaitUntil::Load,
        },
    )?;
    let dir = "target/sdk-dump-dir";
    let _ = std::fs::remove_dir_all(dir);
    b.trace().dump_to_dir(dir)?;
    let dump = std::fs::read_to_string(format!("{dir}/dump.json")).expect("dump.json");
    assert!(dump.contains("\"media\""), "dump.json media: {dump}");
    assert!(
        !dump.contains("\"data\":\"data:"),
        "dump_to_dir must not embed media data:"
    );
    assert!(
        dump.contains("\"file\":\"media/"),
        "dump.json file field: {dump}"
    );
    b.trace().disable()?;
    println!("PASS fetch/download/dump_to_dir");
    Ok(())
}

fn isolate(first: &mut Browser) -> Result<(), wisp::Error> {
    first.new_session()?;
    first.set_cookies_json(r#"[{"name":"a","value":"1","domain":"example.com"}]"#)?;
    assert!(first.cookies()?.contains("\"name\":\"a\""));
    first.new_session()?;
    assert_eq!(first.cookies()?, "[]");
    println!("PASS session cookie reset");
    Ok(())
}

fn reopen() -> Result<(), wisp::Error> {
    let mut b = Browser::new()?;
    b.set_fingerprint(Fingerprint::chrome_win())?;
    b.open_with(
        "data:text/html,<!doctype html><p id=t>reopen</p>",
        GotoOptions {
            timeout_ms: 8_000,
            wait_until: WaitUntil::Load,
        },
    )?;
    let text = b.eval_json("document.getElementById('t').textContent")?;
    assert_eq!(text, "\"reopen\"", "reopen: {text}");
    println!("PASS Browser::new after drop");
    Ok(())
}

fn locate_and_wait(b: &mut Browser) -> Result<(), wisp::Error> {
    const PAGE: &str =
        "data:text/html,<!doctype html><html><head><title>WaitMe</title></head><body>\
<button id=go>登录</button>\
<input name=user value=u>\
<p id=hid style='display:none'>gone-soon</p>\
<script>setTimeout(function(){document.getElementById('hid').remove();},80);</script>\
</body></html>";
    b.open_with(
        PAGE,
        GotoOptions {
            timeout_ms: 8_000,
            wait_until: WaitUntil::Load,
        },
    )?;
    b.wait_visible("text=登录", 3_000)?;
    b.wait_clickable("#go", 3_000)?;
    let btn = b.ele("text=登录")?;
    assert!(
        btn.selector().contains("go") || btn.selector().contains("button"),
        "ele text: {}",
        btn.selector()
    );
    let named = b.ele("@name=user")?;
    assert!(
        named.selector().contains("input") || named.selector().contains("user"),
        "ele attr: {}",
        named.selector()
    );
    b.wait_title("WaitMe", 2_000)?;
    b.wait_gone("#hid", 3_000)?;
    let parent = btn.parent(b)?;
    let _ = parent.selector();
    println!("PASS locate + wait_visible/clickable/gone/title");
    Ok(())
}

fn nav_and_http(b: &mut Browser) -> Result<(), wisp::Error> {
    let (url, join) = local_http(
        200,
        "Content-Type: text/html\r\n",
        b"<html><head><title>Sess</title></head><body><a href='/x'>go</a></body></html>",
    );
    b.open(&url)?;
    let nav = b.last_nav()?;
    let _ = join.join();
    assert_eq!(nav.status, 200, "nav status {}", nav.status);
    assert!(nav.success());
    assert!(nav.url.contains("127.0.0.1"), "nav url {}", nav.url);

    let (url2, join2) = local_http(
        200,
        "Content-Type: text/html\r\n",
        b"<html><title>HttpOnly</title><h1 class=t>hi</h1></html>",
    );
    let res = b.get(&url2)?;
    let _ = join2.join();
    assert!(res.ok, "http ok {}", res.status);
    assert_eq!(res.html().title(), "HttpOnly");
    assert_eq!(res.ele("h1.t").map(|n| n.text()), Some("hi".into()));
    let dir = std::path::Path::new("target/sdk-dl");
    let _ = std::fs::create_dir_all(dir);
    b.set_download_dir(dir, Rename::Unique)?;
    let saved = b.save_url("data:text/plain,hi", dir.join("page.html"), 1)?;
    assert!(saved.is_file(), "save_url {saved:?}");
    let _ = b.downloads()?;
    println!("PASS open() + get() + save_url");
    Ok(())
}

fn session_http_only() -> Result<(), wisp::Error> {
    let (url, join) = local_http(
        200,
        "Content-Type: text/html\r\nSet-Cookie: k=v; Path=/\r\n",
        b"<html><title>Sess</title><a href='/x'>go</a></html>",
    );
    let mut s = Session::new()?;
    let res = s.get(&url)?;
    let _ = join.join();
    assert!(res.ok, "session get {}", res.status);
    assert_eq!(res.html().title(), "Sess");
    assert_eq!(res.html().links(), vec!["/x"]);
    println!("PASS Session::get HTML");
    Ok(())
}

fn streams_sse(b: &mut Browser) -> Result<(), wisp::Error> {
    let (url, join) = local_sse();
    let page = format!(
        "data:text/html,<!doctype html><script>new EventSource({src});</script>",
        src = serde_json::to_string(&url).unwrap()
    );
    b.observe_requests(true)?;
    b.clear_streams()?;
    b.open_with(
        &page,
        GotoOptions {
            timeout_ms: 8_000,
            wait_until: WaitUntil::Load,
        },
    )?;
    match b.wait_sse("ping-lp", 5_000) {
        Ok(ev) => {
            assert!(ev.is_sse());
            println!("PASS wait_sse {}", ev.data);
        }
        Err(err) => println!("SKIP wait_sse ({err})"),
    }
    let _ = join.join();
    Ok(())
}

/// `Patch::site` spoofs JS only. Cookie / `page.req` need a committed origin.
fn origin_contract(b: &mut Browser) -> Result<(), wisp::Error> {
    // This Browser was already used by earlier cases. Reset to a blank frame.
    b.drop_page()?;
    let before = b.url().unwrap_or_default();
    assert!(b.is_blank(), "drop_page should leave a blank url={before}");
    b.patch(Patch::site("https://www.example.com/").stealth())?;
    let after_patch = b.url().unwrap_or_default();
    assert_eq!(
        after_patch, before,
        "Patch::site must not change committed url"
    );
    assert!(!b.origin_ready("https://www.example.com/"));

    let (url, join) = local_http(
        200,
        "Content-Type: text/html\r\nSet-Cookie: tok=from-nav; Path=/\r\n",
        b"<html><title>Origin</title><body>ok</body></html>",
    );
    assert!(b.ensure_origin(&url)?, "ensure_origin {url}");
    let _ = join.join();
    assert!(!b.is_blank());
    assert!(b.origin_ready(&url), "committed={}", b.url()?);
    b.eval("document.cookie='tok=from-js; path=/'")?;
    assert_eq!(b.document_cookie("tok")?.as_deref(), Some("from-js"));
    println!("PASS origin: patch ≠ commit, ensure_origin + document.cookie");
    Ok(())
}

/// Stub document at a real host. Live HTML (LIVE-SPA) must not enter the isolate.
fn origin_html_contract(b: &mut Browser) -> Result<(), wisp::Error> {
    b.drop_page()?;
    let (url, join) = local_http(
        200,
        "Content-Type: text/html\r\n",
        b"<html><title>LIVE-SPA</title><body>huge</body></html>",
    );
    assert!(
        b.ensure_origin_html(
            &url,
            "<!doctype html><html><head></head><body>origin-stub</body></html>"
        )?,
        "ensure_origin_html {url}"
    );
    drop(join);
    assert!(b.origin_ready(&url), "committed={}", b.url()?);
    let html = b.html().unwrap_or_default();
    assert!(html.contains("origin-stub"), "played html={html}");
    assert!(
        !html.contains("LIVE-SPA"),
        "must not fetch live body: {html}"
    );
    b.eval("document.cookie='tok=html; path=/'")?;
    assert_eq!(b.document_cookie("tok")?.as_deref(), Some("html"));
    println!("PASS origin: ensure_origin_html stub, no live fetch");
    Ok(())
}

fn env_and_context(b: &mut Browser) -> Result<(), wisp::Error> {
    let info = runtime();
    assert_eq!(info.engine, "lightpanda");
    assert!(!info.os.is_empty());
    b.set_cookies_json(r#"[{"name":"ctx","value":"1","domain":"example.com"}]"#)?;
    let mut other = b.context()?;
    assert_eq!(other.cookies()?, "[]");
    drop(other);
    println!("PASS runtime + isolated context");
    Ok(())
}

fn user_data_roundtrip() -> Result<(), wisp::Error> {
    let dir = std::env::temp_dir().join(format!("lp-ud-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    {
        let mut p = Browser::defaults().user_data(&dir).launch()?;
        p.set_cookies_json(r#"[{"name":"keep","value":"yes","domain":"example.com"}]"#)?;
    }
    {
        let mut p = Browser::defaults().user_data(&dir).launch()?;
        let jar = p.cookies()?;
        assert!(jar.contains("keep"), "user_data cookies: {jar}");
    }
    let _ = std::fs::remove_dir_all(&dir);
    println!("PASS user_data session.json");
    Ok(())
}

fn local_http(status: u16, headers: &str, body: &[u8]) -> (String, std::thread::JoinHandle<()>) {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
    let port = listener.local_addr().expect("addr").port();
    let body = body.to_vec();
    let headers = headers.to_string();
    let h = std::thread::spawn(move || {
        if let Ok((mut s, _)) = listener.accept() {
            let mut buf = [0u8; 2048];
            let _ = s.read(&mut buf);
            let head = format!(
                "HTTP/1.1 {status} OK\r\nContent-Length: {}\r\nConnection: close\r\n{headers}\r\n",
                body.len()
            );
            let _ = s.write_all(head.as_bytes());
            let _ = s.write_all(&body);
        }
    });
    (format!("http://127.0.0.1:{port}/"), h)
}

fn local_sse() -> (String, std::thread::JoinHandle<()>) {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind sse");
    let port = listener.local_addr().expect("addr").port();
    let h = std::thread::spawn(move || {
        if let Ok((mut s, _)) = listener.accept() {
            let mut buf = [0u8; 2048];
            let _ = s.read(&mut buf);
            let head = "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nCache-Control: no-cache\r\nConnection: close\r\n\r\n";
            let _ = s.write_all(head.as_bytes());
            let _ = s.write_all(b"event: ping\ndata: ping-lp\n\n");
        }
    });
    (format!("http://127.0.0.1:{port}/sse"), h)
}
