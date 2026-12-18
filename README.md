# Wisp — headless browser automation in Rust

**Wisp embeds [Servo](https://github.com/servo/servo) in your Rust application.** Load a JavaScript-driven page, interact with it, and return typed records, visible text or Markdown. The default browser runs in process without Chromium, a browser daemon or a CDP connection.

[中文](https://github.com/0xleft99/wisp/blob/main/README_CN.md) · [Crate](https://crates.io/crates/wisp-browser) · [Examples](https://github.com/0xleft99/wisp/blob/main/crates/wisp/examples/catalog/main.rs) · [Architecture](https://github.com/0xleft99/wisp/blob/main/docs/PROJECT.md) · [License](https://github.com/0xleft99/wisp/blob/main/LICENSE)

## Quick start

```sh
cargo new catalog-reader
cd catalog-reader
cargo add wisp-browser
```

Install **wisp-browser**, but import **wisp**. The package includes the patched Servo sources and a locked engine dependency graph. You do not need to clone this repository, edit a patch table or run a preparation script. Use stable Rust and the [native build prerequisites for Servo](https://book.servo.org/building/building.html). Allow time, disk space and network access for the first build: even a debug application compiles the engine in release mode.

Replace `src/main.rs` with this example. It creates a tiny storefront on the initial blank page. The button updates the cart after a delay, so the program waits for a visible result instead of sleeping. No server, external website or account is needed.

```rust
use wisp::Browser;

fn main() -> wisp::Result<()> {
    let browser = Browser::new()?;
    let page = browser.new_page()?;
    page.evaluate::<()>(r#"
        void (document.body.innerHTML = `
            <h1>Rust Book</h1>
            <button onclick="setTimeout(() => {
                document.querySelector('p').textContent = '1 item';
            }, 50)">Add to cart</button>
            <p>Empty</p>
        `)
    "#)?;

    page.button("Add to cart").click()?;
    page.wait().timeout_secs(5).text("1 item")?;
    println!("{}: {}", page.text("h1")?, page.text("p")?);
    Ok(())
}
```

Run `cargo run`. Expected output:

```text
Rust Book: 1 item
```

For an HTTP example, copy the [self-contained loopback demo](https://github.com/0xleft99/wisp/blob/main/release/smoke.rs) into the same file. It starts a local server on an available port, checks a successful read and a 404, extracts a typed field and evaluates JavaScript.

## Choose a starting point

| Goal | API | What you get |
| --- | --- | --- |
| Read a page once | `browser.read(url)` | One `Document` with URL, title, text, Markdown and semantic nodes |
| Wait for a client-rendered result | `read_when` or `read_options` | A document in which all required text is visible together |
| Fill a form and inspect the result | `open_page` → locator → `wait` | A live page you can keep using |
| Read the current page without navigating | `page.capture()` | Only the projections you select |
| Collect rows | `select_all::<T>()` | A vector of typed records |
| Give an agent a list of actions | `page.snapshot()` | A current set of indexed interactive elements |

## Read a dynamic page and handle failures

Create one long-lived browser per process. The following functions accept an existing browser or page. Supply an HTTP or HTTPS URL you control. A read navigates once; use the returned document rather than calling `read` again just to get Markdown.

```rust
use wisp::Browser;

fn catalog_markdown(browser: &Browser, url: &str) -> wisp::Result<String> {
    let result = browser.read_options(url)
        .require("商品目录")
        .require("搜索")
        .timeout_secs(15)
        .send();

    match result {
        Ok(doc) => Ok(doc.markdown),
        Err(err) => {
            eprintln!("kind={:?} outcome={:?} status={:?}",
                      err.kind(), err.outcome(), err.status());
            Err(err)
        }
    }
}
```

With the default deadline, use `browser.read_when(url, ["商品目录", "搜索"])?`. Loading an error page is not a successful read. Check `err.is_timeout()` for an expired deadline. A denial, challenge or rate limit is a separate outcome; stop and surface it to the caller. An absent status is not HTTP 200. On a live page, `page.status()?` uses the observed main response without sending a second request.

## Search a catalog and extract typed rows

This recipe matches the [catalog fixture](https://github.com/0xleft99/wisp/blob/main/crates/wisp/examples/catalog/catalog.html). Open it with `let page = browser.open_page(url)?;` and call `search(&page)?`. The function searches for “Rust”, waits for the results and extracts each card relative to its own root. The SDK re-exports the derive macro; no second dependency is needed.

```rust
use wisp::{Extract, Page};

#[derive(Debug, Extract)]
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

fn search(page: &Page) -> wisp::Result<Vec<Product>> {
    page.by_placeholder("关键词").fill("Rust")?;
    page.button("搜索").click()?;
    page.wait().timeout_secs(5).visible("#ready")?;
    page.select_all::<Product>()
}
```

The fixture returns two rows. The second has no link, so its `href` is `None`. Attribute extraction preserves a relative value such as `/book`; use `page.find("a").first().href()?` when you need an absolute URL.

| SKU | Name | Price (cents) | href |
| --- | --- | ---: | --- |
| R1 | Rust Book | 5900 | /book |
| R2 | Rust Notes | 1900 | — |

## Fetch data in the page session

Call `quote(&page)?` after `search(&page)?`. The catalog sets a session cookie when the results appear. Without that interaction, its stock and quote endpoints return 401. Use the live page so the requests follow the browser’s origin and cookie rules. `get_json` checks the response status; for a custom request, check it explicitly before decoding.

```rust
use wisp::{Page, Value, json};

fn quote(page: &Page) -> wisp::Result<Value> {
    let stock: Value = page.http().get_json("/stock")?;
    println!("Available: {}", stock["available"]);

    page.http().post("/quote")
        .json(&json!({"sku": "R1", "quantity": 2}))
        .send()?
        .error_for_status()?
        .json()
}
```

## Read several pages without losing individual errors

Use `browser.read_many(urls)?` for a simple batch. Set a concurrency limit when pages are independent. The outer result describes the batch; each item still has its own result, in input order.

```rust
use wisp::Browser;

fn titles(browser: &Browser, urls: &[&str]) -> wisp::Result<()> {
    let results = browser.batch(urls)
        .concurrency(3)
        .run(|page, url| Ok(page.read(url)?.title))?;

    for (index, result) in results.into_iter().enumerate() {
        match result {
            Ok(title) => println!("{index}: {title}"),
            Err(err) => eprintln!("{index}: {:?} {:?}", err.kind(), err.status()),
        }
    }
    Ok(())
}
```

## Use the async API

For an async application, initialize the browser once with `Browser::spawn()?` instead of `Browser::new()?`. Await operations, not builders or locators. This function runs inside your existing executor.

```rust
use wisp::AsyncBrowser;

async fn search_names(browser: &AsyncBrowser, url: &str) -> wisp::Result<Vec<String>> {
    let page = browser.open_page(url).await?;
    page.by_placeholder("关键词").fill("Rust").await?;
    page.button("搜索").click().await?;
    page.wait().visible("#ready").await?;
    page.find(".product .name").texts().await
}
```

## Provide page context to an AI agent

Use a semantic snapshot to show which controls can be acted on. `compact()` gives a short text list. `json()?` includes the URL, title, Markdown and action metadata. Resolve an action against that same snapshot, not against a saved index from another page.

```rust
use wisp::Page;

fn inspect_search(page: &Page) -> wisp::Result<()> {
    let snapshot = page.snapshot()?;
    println!("{}", snapshot.compact());
    if let Some((id, _)) = snapshot.document.actions()
        .find(|(_, node)| node.role == "button" && node.name == "搜索")
    {
        println!("Search enabled: {}", snapshot.element(id)?.enabled()?);
    }
    Ok(())
}
```

Refresh the snapshot after navigation or a change to the target. For content only, use `page.capture().text().markdown().send()?`. Wisp uses software rendering for layout and hit testing. It does not expose screenshots, and semantic checks do not establish visual fidelity.

## Sessions, isolation and performance

- Pages in one browser share same-origin cookies and local storage. Session storage is scoped to a page. Do not mix unrelated users in the same browser.
- For separate stores, install a matching worker with `cargo install --locked wisp-browser --bin wisp-worker`, then pass its trusted executable path to `browser.new_context(worker_path)?`. A worker is not an OS sandbox. Read the [security scope](https://github.com/0xleft99/wisp/blob/main/docs/SECURITY_SCOPE.md) before handling untrusted pages.
- Commands on one page execute in order. Independent pages can overlap network waits, but each additional page can increase peak memory. Close finished pages and measure memory after close, not just throughput.

In a [workspace benchmark with 117 photographs](https://github.com/0xleft99/wisp/blob/main/docs/IMAGE_BENCHMARK.md), three concurrent pages used 7.4–16.8% less peak RSS than the previous build. Throughput varied. Two seconds after closing three apparel pages, the worker retained about 162 MiB more. The registry build uses a separate in-process serialization boundary; these measurements do not predict its performance.

## Examples and project resources

The [catalog example](https://github.com/0xleft99/wisp/blob/main/crates/wisp/examples/catalog/main.rs) includes a local HTTP server, both execution modes and the quote workflow. To run it from a source checkout, follow the [contributor setup](https://github.com/0xleft99/wisp/blob/main/CONTRIBUTING.md) first. Application users only need the installation command above.

```sh
cargo run --locked --release -p wisp --example catalog -- win sync
cargo run --locked --release -p wisp --example catalog -- ios async
```

The platform names select synthetic loopback fixtures, not native browser engines. See the [SDK guide](https://github.com/0xleft99/wisp/blob/main/.agents/skills/wisp/SKILL.md), [tested recipes](https://github.com/0xleft99/wisp/blob/main/crates/wisp/examples/catalog/recipes.rs), [release process](https://github.com/0xleft99/wisp/blob/main/docs/RELEASING.md) and [known limitations](https://github.com/0xleft99/wisp/blob/main/docs/NEXT.md).

Wisp is licensed under [AGPL-3.0-only](https://github.com/0xleft99/wisp/blob/main/LICENSE). Servo and other dependencies retain their [respective licenses and notices](https://github.com/0xleft99/wisp/blob/main/LICENSING.md).
