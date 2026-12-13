use wisp::Browser;

/// Cookie + digital captcha + login.
///
/// ```text
/// LOGIN_URL=https://test.example.com/login \
/// LOGIN_USER=name LOGIN_PASS=secret \
/// LOGIN_COOKIE='sid=xxx; token=yyy' \
/// CAPTCHA=1234 \
/// cargo run --example login
/// ```
///
/// 一次性脚本用 `launch` / `spawn`。服务里复用引擎用 `Browser::shared()?.tab("login")`。
#[tokio::main]
async fn main() -> Result<(), wisp::Error> {
    let url = env("LOGIN_URL", "https://example.com/login");
    let user = env("LOGIN_USER", "user");
    let pass = env("LOGIN_PASS", "pass");
    let cookie = std::env::var("LOGIN_COOKIE").unwrap_or_default();

    let page = Browser::spawn()?;
    if !cookie.is_empty() {
        page.add_cookies(host_of(&url), &cookie).await?;
    }
    page.open(&url).await?;
    page.fill("#username", &user).await?;
    page.fill("#password", &pass).await?;

    if page.wait_selector("#captcha-img", 2_000).await.is_ok() {
        let png = match page.image_bytes("#captcha-img").await {
            Ok(png) => png,
            Err(_) => page.screenshot("#captcha-img").await?,
        };
        let _ = std::fs::create_dir_all("target");
        std::fs::write("target/captcha.png", &png).ok();
        let code = match std::env::var("CAPTCHA") {
            Ok(c) if !c.is_empty() => c,
            _ => {
                println!("wrote target/captcha.png — set CAPTCHA=1234 and rerun");
                return Ok(());
            }
        };
        page.fill("#captcha", &code).await?;
    }

    page.click("button[type=submit]").await?;
    page.pump(800).await?;
    println!("url {}", page.url().await?);
    println!("title {}", page.title().await?);
    Ok(())
}

fn env(key: &str, fallback: &str) -> String {
    std::env::var(key)
        .ok()
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| fallback.into())
}

fn host_of(url: &str) -> String {
    url.split("://")
        .nth(1)
        .unwrap_or(url)
        .split('/')
        .next()
        .unwrap_or(url)
        .split(':')
        .next()
        .unwrap_or(url)
        .to_string()
}
