use wisp::Browser;

fn main() -> Result<(), wisp::Error> {
    // Dedicated engine thread. `.block()` is sync; `.await` works on tokio/async-std.
    let page = Browser::builder()
        .chrome_win()
        .header("Accept-Language", "zh-CN,zh;q=0.9")
        .timeout_ms(8_000)
        .spawn()?;

    page.open("data:text/html,<!doctype html><title>lp</title><p id=t>ok</p>")
        .block()?;
    assert_eq!(page.title().block()?, "lp");
    assert_eq!(
        page.eval_json("document.getElementById('t').textContent")
            .block()?,
        "\"ok\""
    );

    page.hook("*hook.test*")
        .fulfill(200, r#"{"via":"async"}"#)
        .header("content-type", "application/json")
        .add()
        .block()?;
    let got = page
        .eval_json(
            r#"
            new Promise((resolve, reject) => {
              const x = new XMLHttpRequest();
              x.onload = () => resolve(x.responseText);
              x.onerror = () => reject(new Error('xhr failed'));
              x.open('GET', 'https://hook.test/ping');
              x.send();
            })
            "#,
        )
        .block()?;
    assert!(got.contains("async"), "fulfill xhr: {got}");
    println!("ASYNC PASS title+hook");
    Ok(())
}
