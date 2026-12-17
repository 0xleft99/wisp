//! Local catalog: cargo run -p wisp --example catalog -- win sync
mod fixture;
#[cfg(test)]
mod matrix;
#[cfg(test)]
mod recipes;

use serde::Deserialize;
use wisp::{AsyncPage, Browser, Error, ErrorKind, Extract, Fingerprint, Page, Result, json};

fn profile(name: &str) -> Result<Fingerprint> {
    let data = match name {
        "win" => include_str!("profiles/win.json"),
        "mac" => include_str!("profiles/mac.json"),
        "linux" => include_str!("profiles/linux.json"),
        "safari" => include_str!("profiles/safari.json"),
        "ios" => include_str!("profiles/ios.json"),
        "android" => include_str!("profiles/android.json"),
        _ => {
            return Err(Error::new(
                ErrorKind::Invalid,
                "expected win, mac, linux, safari, ios or android",
            ));
        }
    };
    serde_json::from_str(data).map_err(|e| Error::new(ErrorKind::Invalid, e.to_string()))
}

#[derive(Debug, Extract, PartialEq)]
#[wisp(selector = ".product")]
struct Product {
    #[wisp(selector = ":scope", attr = "data-sku")]
    sku: String,
    #[wisp(text = ".name")]
    name: String,
    #[wisp(text = ".price")]
    price_cents: u32,
    #[wisp(selector = "a", attr = "href")]
    href: Option<String>,
}

#[derive(Debug, Deserialize, PartialEq)]
struct Stock {
    available: u32,
}

#[derive(Debug, Deserialize, PartialEq)]
struct Quote {
    sku: String,
    total_cents: u32,
}

#[derive(Debug, PartialEq)]
struct Order {
    products: Vec<Product>,
    stock: Stock,
    quote: Quote,
}

fn order(page: &Page, keyword: &str) -> Result<Order> {
    page.by_placeholder("关键词").fill(keyword)?;
    page.button("搜索").click()?;
    page.wait().timeout_secs(5).visible("#ready")?;

    let products = page.select_all::<Product>()?;
    let item = products
        .first()
        .ok_or_else(|| Error::new(ErrorKind::Invalid, "no products"))?;
    let stock: Stock = page.session().get("/stock")?.error_for_status()?.json()?;
    let payload = json!({"sku": item.sku, "quantity": 2});
    let quote: Quote = page
        .http()
        .post("/quote")
        .json(&payload)
        .send()?
        .error_for_status()?
        .json()?;
    Ok(Order {
        products,
        stock,
        quote,
    })
}

async fn order_async(page: &AsyncPage, keyword: &str) -> Result<Order> {
    page.by_placeholder("关键词").fill(keyword).await?;
    page.button("搜索").click().await?;
    page.wait().timeout_secs(5).visible("#ready").await?;

    let products = page.select_all::<Product>().await?;
    let item = products
        .first()
        .ok_or_else(|| Error::new(ErrorKind::Invalid, "no products"))?;
    let stock: Stock = page
        .session()
        .get("/stock")
        .await?
        .error_for_status()?
        .json()?;
    let payload = json!({"sku": item.sku, "quantity": 2});
    let quote: Quote = page
        .http()
        .post("/quote")
        .json(&payload)
        .send()
        .await?
        .error_for_status()?
        .json()?;
    Ok(Order {
        products,
        stock,
        quote,
    })
}

fn run(name: &str, mode: &str) -> Result<Order> {
    let fp = profile(name)?;
    let site = fixture::Site::start()?;
    let builder = Browser::builder().timeout_secs(15).fingerprint(fp);
    match mode {
        "sync" => {
            let browser = builder.launch()?;
            let page = browser.open_page(&site.url)?;
            let nav = page.last_nav()?;
            if let Some(outcome) = nav.transport_result() {
                return Err(Error::page(outcome, nav.status));
            }
            let result = order(&page, "Rust")?;
            #[cfg(test)]
            {
                matrix::verify(name, &site, page.eval_value("window.first")?, &result)?;
                recipes::inspect(&browser, &page, &site.url)?;
            }
            Ok(result)
        }
        "async" => wisp_runtime::block(async {
            let browser = builder.spawn()?;
            let page = browser.open_page(&site.url).await?;
            let nav = page.last_nav().await?;
            if let Some(outcome) = nav.transport_result() {
                return Err(Error::page(outcome, nav.status));
            }
            let result = order_async(&page, "Rust").await?;
            #[cfg(test)]
            matrix::verify(name, &site, page.eval_value("window.first").await?, &result)?;
            Ok(result)
        }),
        _ => Err(Error::new(ErrorKind::Invalid, "expected sync or async")),
    }
}

fn main() -> Result<()> {
    let mut args = std::env::args().skip(1);
    let name = args.next().unwrap_or_else(|| "win".into());
    let mode = args.next().unwrap_or_else(|| "sync".into());
    let order = run(&name, &mode)?;
    println!(
        "{name}/{mode}: {} products, {} in stock, {} = {} cents",
        order.products.len(),
        order.stock.available,
        order.quote.sku,
        order.quote.total_cents
    );
    for p in order.products {
        println!("{} {} {} {:?}", p.sku, p.name, p.price_cents, p.href);
    }
    Ok(())
}
