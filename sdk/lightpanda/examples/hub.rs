//! Shared engine: two tabs, one cookie jar. A second session is isolated.
//!
//! ```text
//! cargo run --example hub
//! ```

use wisp::{json, Fingerprint, Hub, SlotOpts};

fn main() {
    match run() {
        Ok(()) => println!("HUB=pass"),
        Err(err) => {
            eprintln!("HUB=error {err}");
            std::process::exit(1);
        }
    }
}

fn run() -> Result<(), wisp::Error> {
    let hub = Hub::new();

    let gds = hub.session("gds")?;
    let login = gds.tab("login")?;
    let info = gds.tab("info")?;

    login
        .open("data:text/html,<!doctype html><p id=a>login-tab</p>")
        .block()?;
    info.open("data:text/html,<!doctype html><p id=b>info-tab</p>")
        .block()?;

    let a = login
        .eval_json("document.getElementById('a').textContent")
        .block()?;
    let b = info
        .eval_json("document.getElementById('b').textContent")
        .block()?;
    assert!(a.contains("login-tab"), "{a}");
    assert!(b.contains("info-tab"), "{b}");

    // Same jar: cookie set from either tab is visible to http() / the other tab.
    login
        .add_cookies("example.com", json!({ "sid": "shared" }))
        .block()?;
    let jar = info.slot().cookies().block()?;
    assert!(jar.contains("sid"), "{jar}");

    // Isolated session + other fingerprint (serialized if both run at once).
    let other = hub.session_with(
        "other",
        SlotOpts::default().fingerprint(Fingerprint::chrome_win_laptop()),
    )?;
    let t = other.tab("main")?;
    t.open("data:text/html,<!doctype html><p id=c>other</p>")
        .block()?;
    assert_eq!(other.cookies().block()?, "[]");
    assert!(hub.has("gds") && hub.has("other"));

    // Attach again: same slot, same login tab (page not replaced).
    let again = Hub::new(); // local hub — use the same `hub` in a real API
    let _ = again;
    let login2 = hub.session("gds")?.tab("login")?;
    let still = login2
        .eval_json("document.getElementById('a').textContent")
        .block()?;
    assert!(still.contains("login-tab"), "{still}");

    println!("tabs login={} info={}", login.page_id(), info.page_id());
    Ok(())
}
