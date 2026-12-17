//! Test the same application entry as the CLI in a fresh process for each case.
use super::{Browser, Fingerprint, Order, Result, fixture::Site, json, run};
use std::process::Command;
use wisp::Value;

const CASES: [&str; 6] = ["win", "mac", "linux", "safari", "ios", "android"];

pub fn verify(fp: &Fingerprint, site: &Site, first: Value, order: &Order) -> Result<()> {
    let (platform, os, mobile, width, height, dpr) = match fp.preset.as_deref().unwrap() {
        "windows-chrome" => ("Win32", Some("Windows"), false, 1280, 720, 1),
        "macos-chrome" => ("MacIntel", Some("macOS"), false, 1280, 800, 2),
        "linux-chrome" => ("Linux x86_64", Some("Linux"), false, 1366, 768, 1),
        "macos-safari" => ("MacIntel", None, false, 1152, 720, 2),
        "ios-safari" => ("iPhone", None, true, 390, 760, 3),
        "android-chrome" => ("Linux armv8l", Some("Android"), true, 412, 800, 2),
        _ => unreachable!(),
    };
    assert_eq!(
        first,
        json!({
            "ua":fp.user_agent,"platform":platform,"vendor":fp.vendor,
            "language":fp.language,"languages":fp.languages,"cores":if mobile {4} else {8},
            "memory":if mobile {4} else {8},"touch":if mobile {5} else {0},"webdriver":true,
            "locale":fp.locale,"zone":fp.timezone,
            "screen":[width,height+100,width,height+80],
            "window":[width,height,width,height+64,0,0,dpr]
        })
    );
    assert!(first["ua"].as_str().unwrap().starts_with("WispFixture/"));
    let seen = site.requests.lock().unwrap();
    assert_eq!(
        seen.iter().map(|(p, _)| p.as_str()).collect::<Vec<_>>(),
        ["/catalog", "/stock", "/quote"]
    );
    for (path, h) in seen.iter() {
        assert_eq!(h["user-agent"], first["ua"], "{path}");
        assert_eq!(
            h["accept-language"],
            fp.accept_language.as_deref().unwrap(),
            "{path}"
        );
        if let Some(os) = os {
            assert_eq!(h["sec-ch-ua-platform"], format!("\"{os}\""));
            assert_eq!(h["sec-ch-ua-mobile"], if mobile { "?1" } else { "?0" });
            assert_eq!(
                h["sec-ch-ua"],
                r#""Chromium";v="120", "Google Chrome";v="120""#
            );
            assert_eq!(
                h["sec-ch-ua-full-version-list"],
                r#""Chromium";v="120.1.2.3", "Google Chrome";v="120.1.2.3""#
            );
        } else {
            assert!(
                !h.keys().any(|k| k.starts_with("sec-ch-ua")),
                "unexpected client hints on {path}"
            );
        }
    }
    assert_eq!(order.products.len(), 2);
    let product = &order.products[0];
    assert_eq!(product.name, "Rust Book");
    assert_eq!(product.href.as_deref(), Some("/book"));
    assert_eq!(product.price_cents, 5900);
    assert_eq!(order.products[1].name, "Rust Notes");
    assert_eq!(order.products[1].href, None);
    assert_eq!(order.stock.available, 7);
    assert_eq!(order.quote.sku, product.sku);
    assert_eq!(order.quote.total_cents, 2 * product.price_cents);
    Ok(())
}

#[test]
fn catalog_profiles() -> Result<()> {
    const CHILD: &str = "WISP_CATALOG_FIXTURE_CHILD";
    if let Ok(case) = std::env::var(CHILD) {
        let (name, mode) = case.split_once(':').unwrap();
        assert!(CASES.contains(&name));
        run(name.parse()?, mode)?;
        println!("verified {name}:{mode}");
        return Ok(());
    }
    for name in CASES {
        for mode in ["sync", "async"] {
            let case = format!("{name}:{mode}");
            let child = Command::new(std::env::current_exe().unwrap())
                .args(["--exact", "matrix::catalog_profiles", "--nocapture"])
                .env(CHILD, &case)
                .output()
                .unwrap();
            let out = String::from_utf8_lossy(&child.stdout);
            assert!(
                child.status.success() && out.contains(&format!("verified {case}")),
                "{case}: {out} {}",
                String::from_utf8_lossy(&child.stderr)
            );
            println!(
                "PASS {case}: initial document + 3 HTTP requests + locator + extract + session"
            );
        }
    }
    Ok(())
}

#[test]
fn unauthenticated_requests_do_not_create_a_session() -> Result<()> {
    assert!("not-a-profile".parse::<Fingerprint>().is_err());
    let site = Site::start()?;
    let b = Browser::builder()
        .fingerprint(Fingerprint::windows())
        .launch()?;
    let p = b.open_page(&site.url)?;
    assert_eq!(p.session().get("/stock")?.status, 401);
    assert_eq!(
        p.http()
            .post("/quote")
            .json(&json!({"sku":"R1","quantity":2}))
            .send()?
            .status,
        401
    );
    assert_eq!(p.status()?, Some(200));
    assert!(p.cookies().get("catalog_demo")?.is_none());
    Ok(())
}

// The engine may only initialize once per process. Keep both launch paths independent.
#[test]
fn preset_overrides() -> Result<()> {
    const CHILD: &str = "WISP_CATALOG_OVERRIDE_CASE";
    let Ok(mode) = std::env::var(CHILD) else {
        for mode in ["sync", "async"] {
            let output = Command::new(std::env::current_exe().unwrap())
                .args(["--exact", "matrix::preset_overrides", "--nocapture"])
                .env(CHILD, mode)
                .output()
                .unwrap();
            let stdout = String::from_utf8_lossy(&output.stdout);
            assert!(
                output.status.success() && stdout.contains("overrides verified"),
                "{stdout} {}",
                String::from_utf8_lossy(&output.stderr)
            );
            println!(
                "PASS {mode}: region + width + nested patch + second page + loopback boundary"
            );
        }
        return Ok(());
    };
    // A plain language override is deliberately independent of the ordered list.
    let conflict = Fingerprint::ios().language("zh-CN");
    assert!(
        matches!(Browser::builder().fingerprint(conflict).launch(), Err(e) if e.kind==wisp::ErrorKind::Invalid)
    );
    let fp = Fingerprint::ios()
        .region("zh-CN", "Asia/Shanghai")
        .viewport_width(393)
        .apply(json!({"viewport":{"outerWidth":400}}))?;
    let site = Site::start()?;
    let builder = Browser::builder().fingerprint(fp);
    let docs: [Value; 2] = match mode.as_str() {
        "sync" => {
            let browser = builder.launch()?;
            assert_eq!(
                browser.open("https://127.0.0.1/").unwrap_err().kind,
                wisp::ErrorKind::Invalid
            );
            browser.read_when(&site.url, ["商品目录"])?;
            let other = browser.open_page(&site.url)?;
            [
                browser.eval_value("window.first")?,
                other.eval_value("window.first")?,
            ]
        }
        "async" => wisp_runtime::block(async {
            let browser = builder.spawn()?;
            assert_eq!(
                browser.open("https://127.0.0.1/").await.unwrap_err().kind,
                wisp::ErrorKind::Invalid
            );
            browser.read_when(&site.url, ["商品目录"]).await?;
            let other = browser.open_page(&site.url).await?;
            Ok::<_, wisp::Error>([
                browser.eval_value("window.first").await?,
                other.eval_value("window.first").await?,
            ])
        })?,
        _ => panic!("unexpected mode"),
    };
    assert_eq!(docs[0], docs[1]);
    assert_eq!(docs[0]["window"], json!([393, 760, 400, 824, 0, 0, 3]));
    assert_eq!(docs[0]["platform"], "iPhone");
    assert_eq!(docs[0]["zone"], "Asia/Shanghai");
    assert_eq!(docs[0]["locale"], "zh-CN");
    assert_eq!(docs[0]["language"], "zh-CN");
    assert_eq!(docs[0]["languages"], json!(["zh-CN", "zh"]));
    let observed = site.requests.lock().unwrap();
    assert_eq!(observed.len(), 2);
    for (path, headers) in observed.iter() {
        assert_eq!(path, "/catalog");
        assert_eq!(headers["accept-language"], "zh-CN,zh;q=0.8");
        assert_eq!(headers["user-agent"], docs[0]["ua"]);
        assert!(!headers.contains_key("sec-ch-ua"));
    }
    println!("overrides verified {mode}");
    Ok(())
}
