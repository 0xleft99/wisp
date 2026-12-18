//! Asynchronous lifetime checks use the real owner thread without an async runtime.
use wisp::{Browser, By, ErrorKind, Result};
use wisp_runtime::block;

#[test]
fn async_workflow() -> Result<()> {
    let browser = Browser::spawn()?;
    block(async {
        let page = browser.new_page().await?;
        page.evaluate::<()>(
            "void(document.body.innerHTML='<h1>Sample</h1><button id=b>Continue</button>')",
        )
        .await?;
        page.evaluate::<()>("void(document.querySelector('#b').onclick=e=>document.title=e.isTrusted?'clicked':'bad')").await?;
        page.locator(By::role("button", Some("Continue")))
            .click()
            .await?;
        page.wait_script("document.title==='clicked'", 1000).await?;
        assert_eq!(page.title().await?, "clicked");
        assert_eq!(browser.title().await?, "");
        let late = page.evaluate::<u32>("new Promise(resolve=>setTimeout(()=>resolve(123),2000))");
        drop(late);
        assert_eq!(page.evaluate::<u32>("17").await?, 17);
        assert_eq!(page.document().await?.nodes[0].role, "heading");
        page.close().await?;
        assert_eq!(page.title().await.unwrap_err().kind, ErrorKind::Closed);
        Ok(())
    })
}

#[test]
fn invalid_viewport() {
    assert!(
        matches!(Browser::builder().viewport(0,500).launch(),Err(e) if e.kind==ErrorKind::Invalid)
    );
}
