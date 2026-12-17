//! Each subprocess gets its own Servo initialization. Never contact a public origin.
use std::{
    collections::BTreeMap,
    io::{BufRead, BufReader, Write},
    net::TcpListener,
    process::Command,
    sync::mpsc,
    time::Duration,
};
use wisp::{Browser, ErrorKind, Fingerprint, PageResult, Value, json};

const HTML: &str = r#"<!doctype html><head><script>
const n=navigator;
window.first = {
 ua:n.userAgent, platform:n.platform, language:n.language, languages:n.languages,
 vendor:n.vendor, cores:n.hardwareConcurrency, memory:n.deviceMemory, touch:n.maxTouchPoints,
 webdriver:n.webdriver, rtt:n.connection?.rtt, down:n.connection?.downlink,
 zone:Intl.DateTimeFormat().resolvedOptions().timeZone,
 locale:new Intl.DateTimeFormat().resolvedOptions().locale,
 explicit:new Intl.DateTimeFormat('en-US',{timeZone:'UTC'}).resolvedOptions().timeZone,
 screen:[screen.width,screen.height,screen.availWidth,screen.availHeight],
 viewport:[innerWidth,innerHeight,outerWidth,outerHeight,screenX,screenY,devicePixelRatio],
 report:window.__wispFixture?.unsupported
};
</script></head><body><button style="position:absolute;left:50px;top:20px;width:50px;height:30px" onclick="document.title='clicked'">fixture ready</button></body>"#;

// Preserve the original synthetic values, including the partial/default controls.
fn fixture_input(variant: &str) -> Option<Fingerprint> {
    let fp = match variant {
        "a" => Fingerprint::new()
            .preset("chrome")
            .user_agent("LocalFixture Chrome/120.0.0.0")
            .ua_full_version("120.1.2.3")
            .platform("Linux x86_64")
            .architecture("x86")
            .region("de-DE", "Europe/Berlin")
            .hardware_concurrency(6)
            .device_memory(4.0)
            .max_touch_points(0)
            .webdriver(true)
            .connection_rtt(25)
            .connection_downlink(5.5)
            .screen(1200, 900)
            .available_screen(1180, 860)
            .viewport(620, 400)
            .outer_size(640, 440)
            .dpr(2.0)
            .screen_position(4, 8),
        "b" => Fingerprint::new()
            .user_agent("LocalFixture/2")
            .vendor("Test")
            .platform("FixtureOS")
            .region("fr-FR", "Asia/Tokyo")
            .languages(["fr-FR"])
            .accept_language("fr-FR")
            .hardware_concurrency(2)
            .device_memory(8.0)
            .max_touch_points(3)
            .webdriver(false)
            .connection_rtt(10)
            .connection_downlink(3.0)
            .screen(900, 700)
            .available_screen(880, 670)
            .viewport(500, 300)
            .outer_size(600, 350)
            .dpr(1.0)
            .screen_position(0, 2),
        "partial" => Fingerprint::new().hardware_concurrency(7),
        "default" => return None,
        _ => panic!("unknown case"),
    };
    assert_eq!(
        fp,
        serde_json::from_slice(&serde_json::to_vec(&fp).unwrap()).unwrap()
    );
    Some(fp)
}

#[test]
fn profile_child() -> wisp::Result<()> {
    let Ok(case) = std::env::var("WISP_FIXTURE_CASE") else {
        return Ok(());
    };
    let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let origin = format!("http://{}", listener.local_addr().unwrap());
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        for mut conn in listener.incoming().flatten() {
            conn.set_read_timeout(Some(Duration::from_secs(3))).unwrap();
            let mut lines = BufReader::new(&conn).lines().map_while(|s| s.ok());
            let Some(line) = lines.next() else { continue };
            let mut fields = BTreeMap::new();
            for line in lines.take_while(|s| !s.is_empty()) {
                if let Some((key, val)) = line.split_once(':') {
                    let key = key.to_ascii_lowercase();
                    if matches!(key.as_str(), "user-agent" | "accept-language")
                        || key.starts_with("sec-ch-ua")
                    {
                        fields.insert(key, val.trim().to_string());
                    }
                }
            }
            if line.starts_with("GET /fixture") || line.starts_with("GET /data") {
                let _ = tx.send(fields);
            }
            let _ = write!(
                conn,
                "HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n{}",
                HTML.len(),
                HTML
            );
        }
    });
    let mut builder = Browser::builder();
    if let Some(fp) = fixture_input(&case) {
        builder = builder.fingerprint(fp);
    }
    let browser = builder.launch()?;
    if case != "default" {
        assert_eq!(
            browser.open("https://127.0.0.1/").unwrap_err().kind,
            ErrorKind::Invalid
        );
    }
    let mut previous = None;
    let other = browser.new_page()?;
    for (i, page) in [&*browser, &other, &other].into_iter().enumerate() {
        let read = page.open_document(&format!("{origin}/fixture{i}"), &["fixture ready"])?;
        assert_eq!(read.outcome, PageResult::Content);
        assert_eq!(read.nav.status, Some(200));
        let first: Value = page.evaluate("window.first")?;
        assert_eq!(first["explicit"], "UTC");
        if case != "default" {
            assert_eq!(first["report"], json!([]));
        }
        if let Some(prev) = previous {
            assert_eq!(first, prev);
        }
        previous = Some(first.clone());
        let headers = rx.recv_timeout(Duration::from_secs(3)).unwrap();
        assert_eq!(first["ua"], headers["user-agent"]);
        page.session().get("/data")?;
        assert_eq!(headers, rx.recv_timeout(Duration::from_secs(3)).unwrap());
        if case == "a" {
            assert_eq!(headers["accept-language"], "de-DE,de;q=0.8");
            assert_eq!(
                headers["sec-ch-ua"],
                r#""Chromium";v="120", "Google Chrome";v="120""#
            );
            assert_eq!(
                headers["sec-ch-ua-full-version-list"],
                r#""Chromium";v="120.1.2.3", "Google Chrome";v="120.1.2.3""#
            );
            assert_eq!(headers["sec-ch-ua-platform"], "\"Linux\"");
            assert_eq!(headers["sec-ch-ua-mobile"], "?0");
            assert_eq!(
                first,
                json!({"ua":"LocalFixture Chrome/120.0.0.0","platform":"Linux x86_64","language":"de-DE","languages":["de-DE","de"],"vendor":"Google Inc.","cores":6,"memory":4,"touch":0,"webdriver":true,"rtt":25,"down":5.5,"zone":"Europe/Berlin","locale":"de-DE","explicit":"UTC","screen":[1200,900,1180,860],"viewport":[620,400,640,440,4,8,2],"report":[]})
            );
        } else if case == "b" {
            assert_eq!(headers["accept-language"], "fr-FR");
            assert!(!headers.contains_key("sec-ch-ua"));
            assert_eq!(
                first,
                json!({"ua":"LocalFixture/2","platform":"FixtureOS","language":"fr-FR","languages":["fr-FR"],"vendor":"Test","cores":2,"memory":8,"touch":3,"webdriver":false,"rtt":10,"down":3,"zone":"Asia/Tokyo","locale":"fr-FR","explicit":"UTC","screen":[900,700,880,670],"viewport":[500,300,600,350,0,2,1],"report":[]})
            );
        }
        page.click("button")?;
        page.wait_title("clicked", 2000)?;
    }
    println!("FIXTURE={}", previous.unwrap());
    Ok(())
}

fn run(case: &str) -> Value {
    let result = Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "profile_child",
            "--nocapture",
            "--test-threads=1",
        ])
        .env("WISP_FIXTURE_CASE", case)
        .output()
        .unwrap();
    let out = String::from_utf8_lossy(&result.stdout);
    assert!(
        result.status.success(),
        "{case}: {out} {}",
        String::from_utf8_lossy(&result.stderr)
    );
    serde_json::from_str(
        out.split_once("FIXTURE=")
            .unwrap()
            .1
            .lines()
            .next()
            .unwrap(),
    )
    .unwrap()
}

#[test]
fn independent_engines_and_partial_defaults() {
    assert_eq!(run("a"), run("a"));
    run("b");
    let mut base = run("default");
    assert!(base.get("report").is_none());
    base["cores"] = 7.into();
    base["report"] = json!([]);
    assert_eq!(run("partial"), base);
}

#[test]
fn invalid_values_before_engine_start() {
    for bad in [
        json!({"userAgent":"test\r\nInvalid: x"}),
        json!({"viewport":{"deviceScaleFactor":0}}),
        json!({"language":"en","languages":["de"]}),
    ] {
        assert!(
            matches!(Browser::builder().fingerprint(serde_json::from_value(bad).unwrap()).launch(),Err(e) if e.kind==ErrorKind::Invalid)
        );
    }
}
