//! Public SDK contracts. Only synthetic local traffic; no host browser or profile.
mod business_fixture;
use business_fixture::{Product, fixture};
use std::time::Duration;
use wisp::{Browser, PageResult, Result, Value, json};
#[test]
fn public_business_surface() -> Result<()> {
    let url = fixture();
    let b = Browser::builder().timeout_secs(6).launch()?;
    let deny = format!("{url}/deny");
    let p = b.open_page(&url)?;
    assert_eq!(
        p.status()?,
        Some(200),
        "{:?} {:?}",
        p.last_nav()?,
        p.page_result()?
    );
    assert!(p.http_success()?);
    p.wait().script("document.readyState === 'complete'")?;
    assert!(p.has_content()?);
    assert_eq!(p.text("h2")?, "Alpha");
    assert_eq!(p.attr("h2", "missing")?, None);
    p.wait().title("catalog")?;
    p.wait().url(&url)?;
    p.wait().timeout_secs(1).selector("h2")?;
    p.wait().text("Beta")?;
    p.wait().enabled("#q")?;
    p.wait().gone(".gone")?;
    p.wait().hidden("#hidden")?;
    p.wait().count(".product", 2)?;
    p.wait().min_count(".product", 1)?;
    p.wait().visible("#name")?;
    assert!(
        p.wait()
            .timeout_ms(50)
            .visible("#hidden")
            .unwrap_err()
            .is_timeout()
    );
    assert!(p.exists("#q")? && !p.exists(".absent")?);
    assert!(p.find("#c").checked()? && p.email().editable()? && !p.button("disabled").enabled()?);
    assert!(p.password().exists()? && p.phone().exists()? && p.by_role("link").exists()?);
    assert!(!p.find("#hidden").visible()?);
    let items = p.find(".product");
    assert_eq!(items.count()?, 2);
    assert_eq!(items.first().find("h2").text()?, "Alpha");
    assert_eq!(items.last().find("h2").text()?, "Beta");
    assert_eq!(items.nth(1).find("b").text()?, "7");
    assert_eq!(p.find("h2").texts()?, ["Alpha", "Beta"]);
    assert_eq!(p.find("h2").nth(1).texts()?, ["Beta"]);
    assert!(!p.find("h2").nth(2).exists()?);
    assert_eq!(p.find("a").attrs("href")?, ["/one"]);
    assert_eq!(p.links()?[0].href, format!("{url}/one"));
    assert!(p.images()?.is_empty());
    assert!(p.link("More").href()?.unwrap().ends_with("/one"));
    assert!(items.first().html()?.contains("Alpha"));
    p.fill_form([("#q", "Rust"), ("#name", "test@example.test")])?;
    assert_eq!(p.by_placeholder("keyword").value()?, "Rust");
    p.find("form").button("Search").click()?;
    p.wait().title("done")?;
    assert_eq!(p.shadow("#shadow").find("button").text()?, "Nested");
    p.shadow("#shadow").button("Nested").click()?;
    p.wait().title("shadow")?;
    assert_eq!(p.frame("#frame").find("button").text()?, "Frame");
    p.frame("#frame").button("Frame").click()?;
    p.wait().title("frame")?;
    let value = "a'\"\n\\{}";
    assert_eq!(p.call::<String>("s=>s", value)?, value);
    assert_eq!(p.js::<i32>("Promise.resolve(42)")?, 42);
    let products = p.select_all::<Product>()?;
    assert_eq!(products.len(), 2);
    assert_eq!(products[1].link, None);
    assert_eq!(products[1].count, 7);
    assert_eq!(p.select::<Product>()?.name, "Alpha");
    let dynamic = p
        .extract(".product")
        .text("title", "h2")
        .attr("url", "a", "href")
        .json()?;
    assert_eq!(dynamic[0]["url"], "/one");
    assert!(dynamic[1]["url"].is_null());
    assert_eq!(
        p.extract(".product").text("title", "h2").one::<Value>()?["title"],
        "Alpha"
    );
    assert_eq!(
        p.extract(".product")
            .text("title", "h2")
            .all::<Value>()?
            .len(),
        2
    );
    let doc = p.capture().text().markdown().send()?;
    let full = p.document()?;
    assert!(doc.nodes.is_empty());
    assert_eq!(doc.text, full.text);
    assert_eq!(doc.markdown, full.markdown);
    assert_eq!(p.semantic()?, full.nodes);
    let snap = p.snapshot()?;
    assert!(snap.compact().contains("Search") && snap.json()?.contains("actions"));
    let id = snap
        .document
        .actions()
        .find(|(_, n)| n.name == "Search")
        .unwrap()
        .0;
    snap.element(id)?.click()?;
    p.wait().title("done")?;
    p.evaluate::<()>("void document.querySelector('form button').replaceWith(document.querySelector('form button').cloneNode(true))")?;
    assert!(snap.element(id)?.click().is_err());
    let local = p.local_storage();
    local.set_json("x", &json!({"a":1}))?;
    assert_eq!(local.get_json::<Value>("x")?["a"], 1);
    assert_eq!(local.len()?, 1);
    assert!(local.has("x")? && local.keys()?.contains(&"x".to_owned()));
    p.session_storage().set("s", "1")?;
    assert_eq!(p.session_storage().get("s")?.as_deref(), Some("1"));
    p.cookies().set("theme", "dark")?;
    assert_eq!(p.cookies().get("theme")?.as_deref(), Some("dark"));
    assert!(p.cookies().set("a", "b; Path=/").is_err());
    let http = p.http();
    let r: Value = http
        .post("/api?x=1")
        .header("X-Test", "yes")
        .query(&[("q", "a b")])
        .json(&json!({"n":1}))
        .timeout_secs(3)
        .send()?
        .error_for_status()?
        .json()?;
    assert_eq!(r["path"], "/api?x=1&q=a+b");
    assert_eq!(r["tag"], "yes");
    assert_eq!(r["body"], r#"{"n":1}"#);
    assert_eq!(r["mime"], "application/json");
    let r: Value = http
        .put("/api")
        .headers([("X-Test", "two")])
        .form(&[("k", "x y")])
        .send()?
        .json()?;
    assert_eq!(r["body"], "k=x+y");
    assert_eq!(
        http.patch("/api").body("p").send()?.json::<Value>()?["body"],
        "p"
    );
    assert_eq!(
        http.delete("/api").send()?.json::<Value>()?["method"],
        "DELETE"
    );
    assert!(http.head("/api").send()?.body.is_empty());
    assert_eq!(http.get_json::<Value>("/api")?["method"], "GET");
    assert!(
        http.get("/limit")
            .send()?
            .error_for_status()
            .unwrap_err()
            .is_rate_limited()
    );
    let isolated = b.new_context(env!("CARGO_BIN_EXE_wisp-worker"))?;
    let other = isolated.open_page(&url)?;
    assert!(other.local_storage().is_empty()? && other.cookies().get("theme")?.is_none());
    other.local_storage().set("x", "other")?;
    assert_eq!(local.get_json::<Value>("x")?["a"], 1);
    assert_eq!(isolated.read(&url)?.title, "catalog");
    drop(other);
    assert_eq!(isolated.page_count()?, 1);
    drop(isolated);
    local.remove("x")?;
    assert!(local.is_empty()?);
    let err = p.read(&deny).unwrap_err();
    assert_eq!(err.outcome(), Some(PageResult::AccessDenied));
    assert!(err.is_denied() && err.status() == Some(403));
    assert_eq!(p.read_when(&url, ["alpha", "Beta"])?.title, "catalog");
    assert!(snap.element(id)?.click().is_err());
    assert!(
        p.read_options(&url)
            .require("Beta")
            .timeout_secs(3)
            .send()?
            .text
            .contains("Alpha")
    );
    assert!(
        p.read_options(&url)
            .require("never present")
            .timeout_secs(1)
            .send()
            .unwrap_err()
            .is_timeout()
    );
    let batch = b.read_many([&url, &deny])?;
    assert!(batch[0].is_ok() && batch[1].as_ref().unwrap_err().is_denied());
    let rows = b.batch([&url, &url]).concurrency(2).run(|page, url| {
        page.open(url)?;
        page.select_all::<Product>()
    })?;
    assert_eq!(rows[1].as_ref().unwrap().len(), 2);
    let ap = p.as_async();
    let waiting = ap.wait().timeout_ms(1500).script("false");
    let same = ap.title();
    let start = std::time::Instant::now();
    assert_eq!(b.title()?, "");
    assert!(start.elapsed() < Duration::from_millis(1400));
    drop(waiting);
    assert_eq!(same.block()?, "catalog");
    wisp_runtime::block(async {
        ap.wait().visible("h2").await?;
        assert_eq!(ap.find("h2").last().text().await?, "Beta");
        assert_eq!(ap.select_all::<Product>().await?.len(), 2);
        assert_eq!(ap.http().get_json::<Value>("/api").await?["method"], "GET");
        assert_eq!(ap.call::<String>("s=>s", "async").await?, "async");
        assert_eq!(ap.read(&url).await?.title, "catalog");
        assert!(ap.snapshot().await?.compact().contains("Search"));
        Ok(())
    })
}
