//! Test the same application entry as the CLI in a fresh process for each case.
use super::{Browser, Order, Result, fixture::Site, json, profile, run};
use std::process::Command;
use wisp::Value;

const CASES: [&str; 6] = ["win", "mac", "linux", "safari", "ios", "android"];

pub fn verify(name: &str, site: &Site, first: Value, order: &Order) -> Result<()> {
    let (platform, os, mobile, width, height, dpr) = match name {
        "win" => ("Win32", Some("Windows"), false, 1280, 720, 1),
        "mac" => ("MacIntel", Some("macOS"), false, 1280, 800, 2),
        "linux" => ("Linux x86_64", Some("Linux"), false, 1366, 768, 1),
        "safari" => ("MacIntel", None, false, 1152, 720, 2),
        "ios" => ("iPhone", None, true, 390, 760, 3),
        "android" => ("Linux armv8l", Some("Android"), true, 412, 800, 2),
        _ => unreachable!(),
    };
    let fp = profile(name)?;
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
        run(name, mode)?;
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
    assert!(profile("not-a-profile").is_err());
    let site = Site::start()?;
    let b = Browser::builder().fingerprint(profile("win")?).launch()?;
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
