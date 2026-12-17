//! Additional recipes exercised on each synchronous fixture by the example tests.
use super::{Product, Stock};
use wisp::{Browser, Page, Result, Value, json};

pub fn inspect(browser: &Browser, page: &Page, url: &str) -> Result<()> {
    // Wait for application conditions, not a fixed sleep.
    page.wait().title("Catalog")?;
    page.wait().url("/catalog")?;
    page.wait().gone("#loading")?;
    page.wait().enabled("#search")?;
    page.wait().count(".product", 2)?;
    page.wait().text("查询完成")?;
    assert_eq!(page.by_placeholder("关键词").value()?, "Rust");
    assert!(page.button("搜索").enabled()?);
    let cards = page.find(".product");
    assert_eq!(cards.first().find(".name").text()?, "Rust Book");
    assert_eq!(cards.nth(1).find(".price").text()?, "1900");
    assert!(!cards.last().find("a").exists()?);
    assert_eq!(cards.attrs("data-sku")?, ["R1", "R2"]);
    assert_eq!(page.find(".name").texts()?, ["Rust Book", "Rust Notes"]);
    assert_eq!(page.attr("a", "href")?.as_deref(), Some("/book"));
    assert!(page.find("a").href()?.unwrap().ends_with("/book"));
    assert_eq!(page.links()?.len(), 1);
    assert!(page.images()?.is_empty());

    // Fixed schema vs. runtime-selected fields. Raw attributes are not absolute URLs.
    let first = page.select::<Product>()?;
    let rows = page
        .extract(".product")
        .text("name", ".name")
        .attr("sku", ":scope", "data-sku")
        .attr("href", "a", "href")
        .json()?;
    assert_eq!(rows[0]["sku"], first.sku);
    assert!(rows[1]["href"].is_null());

    // Capture only what is needed. Indexed actions belong to this snapshot.
    let content = page.capture().text().markdown().send()?;
    assert!(content.text.contains("Rust Book") && content.markdown.contains("# 商品目录"));
    let snapshot = page.snapshot()?;
    assert!(snapshot.compact().contains("搜索"));
    let actions: Value = serde_json::from_str(&snapshot.json()?).unwrap();
    assert!(!actions["actions"].as_array().unwrap().is_empty());
    let (id, _) = snapshot
        .document
        .actions()
        .find(|(_, node)| node.role == "button" && node.name == "搜索")
        .unwrap();
    assert!(snapshot.element(id)?.enabled()?);
    assert!(page.http_success()? && page.has_content()?);
    assert!(page.request_count()? >= 3);
    assert!(!page.drain_events()?.events.is_empty());

    // Same-origin pages share the cookie and localStorage, not sessionStorage.
    assert_eq!(
        page.local_storage().get("lastQuery")?.as_deref(),
        Some("Rust")
    );
    assert_eq!(
        page.session_storage().get("step")?.as_deref(),
        Some("searched")
    );
    let prefs = json!({"currency":"CNY"});
    page.local_storage().set_json("preferences", &prefs)?;
    let another = browser.open_page(url)?;
    assert_eq!(
        another.local_storage().get_json::<Value>("preferences")?,
        prefs
    );
    assert!(another.session_storage().get("step")?.is_none());
    let stock: Stock = another.http().get_json("/stock")?;
    assert_eq!(stock.available, 7);
    another.close()?;
    page.local_storage().remove("preferences")?;

    // These are separate jobs: each read navigates once and may fail independently.
    let doc = browser.read_when(url, ["商品目录", "搜索"])?;
    assert_eq!(doc.title, "Catalog");
    let limited = browser
        .read_options(url)
        .require("商品目录")
        .timeout_secs(5)
        .send()?;
    assert!(!limited.text.is_empty());
    let missing = url.replace("/catalog", "/missing");
    let results = browser.read_many([url, missing.as_str()])?;
    assert_eq!(results[0].as_ref().unwrap().title, "Catalog");
    assert_eq!(results[1].as_ref().unwrap_err().status(), Some(404));
    let titles = browser
        .batch([url, url])
        .concurrency(2)
        .run(|p, u| Ok(p.read(u)?.title))?
        .into_iter()
        .collect::<Result<Vec<_>>>()?;
    assert_eq!(titles, ["Catalog", "Catalog"]);
    Ok(())
}
