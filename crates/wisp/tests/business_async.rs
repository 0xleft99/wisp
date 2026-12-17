mod business_fixture;
use business_fixture::{Product, fixture};
use wisp::{Browser, Result, Value, json};

#[test]
fn async_business_surface() -> Result<()> {
    let url = fixture();
    let browser = Browser::spawn()?;
    wisp_runtime::block(async {
        let p = browser.open_page(&url).await?;
        assert!(browser.capabilities().javascript);
        assert_eq!(browser.page_count().await?, 2);
        assert_eq!(p.read_when(&url, ["Beta"]).await?.title, "catalog");
        p.fill_form([("#q", "async")]).await?;
        assert_eq!(p.by_placeholder("keyword").value().await?, "async");
        p.button("Search").click().await?;
        p.wait().title("done").await?;
        assert_eq!(p.find_all("h2").await?.len(), 2);
        assert_eq!(p.find("h2").first().text().await?, "Alpha");
        assert_eq!(p.by_text("Beta").attr("id").await?, None);
        let row = p.select::<Product>().await?;
        assert_eq!(row.name, "Alpha");
        assert_eq!(row.link.as_deref(), Some("/one"));
        assert_eq!(row.count, 3);
        assert_eq!(
            p.extract(".product").text("n", "b").json().await?[1]["n"],
            "7"
        );
        assert!(p.capture().markdown().send().await?.text.is_empty());
        let s = p.snapshot().await?;
        let id = s
            .document
            .actions()
            .find(|(_, n)| n.name == "keyword")
            .unwrap()
            .0;
        s.element(id)?.fill("bound").await?;
        assert_eq!(p.find("#q").value().await?, "bound");
        p.session().set_storage("test", "x").await?;
        assert_eq!(p.local_storage().get("test").await?.as_deref(), Some("x"));
        p.cookies().set("theme", "blue").await?;
        assert_eq!(p.cookies().get("theme").await?.as_deref(), Some("blue"));
        let r = p
            .http()
            .post("/api")
            .json(&json!({"a":1}))
            .send()
            .await?
            .error_for_status()?
            .json::<Value>()?;
        assert_eq!(r["method"], "POST");
        let rows = browser
            .batch([&url, &url])
            .concurrency(2)
            .run(|page, url| async move {
                page.open(&url).await?;
                page.select_all::<Product>().await
            })
            .await?;
        assert_eq!(rows[1].as_ref().unwrap().len(), 2);
        let items = browser
            .read_many([url.clone(), format!("{url}/deny")])
            .await?;
        assert!(items[0].is_ok() && items[1].as_ref().unwrap_err().is_denied());
        let isolated = browser
            .new_context(env!("CARGO_BIN_EXE_wisp-worker"))
            .await?;
        isolated.open(&url).await?;
        assert_eq!(isolated.cookies().get("theme").await?, None);
        assert_eq!(isolated.local_storage().get("test").await?, None);
        let pool = browser
            .worker_pool(env!("CARGO_BIN_EXE_wisp-worker"), 2)
            .await?;
        let docs = pool.read_many([url.clone(), format!("{url}/deny")]).await?;
        assert_eq!(docs[0].as_ref().unwrap().title, "catalog");
        assert!(docs[1].as_ref().unwrap_err().is_denied());
        Ok(())
    })
}
