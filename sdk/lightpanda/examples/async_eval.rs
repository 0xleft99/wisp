//! 异步测试：不补环境（无 Patch），只 spawn + eval / 协议。
//! 引擎在专用线程；调用方 `.block()` 或 `.await`，表面和同步 `Browser` 一样。

use wisp::{block_on, Browser};

fn main() {
    match run() {
        Ok(()) => println!("ALL PASS"),
        Err(err) => {
            eprintln!("FAIL: {err}");
            std::process::exit(1);
        }
    }
}

fn run() -> Result<(), wisp::Error> {
    eval_on_data()?;
    eval_promise()?;
    stub_origin_then_eval()?;
    tokio_await_eval()?;
    Ok(())
}

/// 1. 不补环境：data 文档里直接 eval。
fn eval_on_data() -> Result<(), wisp::Error> {
    let page = Browser::spawn()?;
    page.open("data:text/html,<!doctype html><title>t</title><p id=n>7</p>")
        .block()?;
    let n = page
        .eval("document.getElementById('n').textContent")
        .block()?;
    assert!(n.contains('7'), "eval={n}");
    assert_eq!(page.title().block()?, "t");
    println!("PASS spawn + eval (no Patch)");
    Ok(())
}

/// 2. `eval_json` 会等 Promise，结果恒为 JSON。
fn eval_promise() -> Result<(), wisp::Error> {
    let page = Browser::spawn()?;
    page.open("data:text/html,<!doctype html><body></body>")
        .block()?;
    let got = page
        .eval_json("Promise.resolve({ok:1, from:'js'})")
        .block()?;
    assert!(got.contains("\"ok\":1"), "eval_json={got}");
    println!("PASS eval_json awaits Promise");
    Ok(())
}

/// 3. stub 钉在真实 host 上再 eval。没有 Patch，cookie / XHR 跟 committed URL。
fn stub_origin_then_eval() -> Result<(), wisp::Error> {
    let page = Browser::spawn()?;
    assert!(
        page.ensure_origin_html(
            "https://www.example.com/",
            "<!doctype html><html><head></head><body>stub</body></html>"
        )
        .block()?,
        "ensure_origin_html"
    );
    let href = page.eval("String(location.href)").block()?;
    let html = page.html().block()?;
    assert!(
        page.origin_ready("https://www.example.com/").block()?,
        "committed={}",
        page.url().block()?
    );
    assert!(html.contains("stub"), "html={html}");
    assert!(
        href.contains("example.com"),
        "location after stub href={href}"
    );
    page.eval("document.cookie='tok=async; path=/'").block()?;
    assert_eq!(
        page.document_cookie("tok").block()?.as_deref(),
        Some("async")
    );
    println!("PASS ensure_origin_html + eval + document.cookie (no Patch)");
    Ok(())
}

/// 4. 同一套 API，`.await`。`block_on` 不要求业务带 tokio runtime。
fn tokio_await_eval() -> Result<(), wisp::Error> {
    block_on(async {
        let page = Browser::spawn()?;
        page.open("data:text/html,<!doctype html><p id=x>hi</p>")
            .await?;
        let text = page
            .eval("document.getElementById('x').textContent")
            .await?;
        assert!(text.contains("hi"), "await eval={text}");
        page.quit().await?;
        println!("PASS .await eval via block_on");
        Ok(())
    })
}
