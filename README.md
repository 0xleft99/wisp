# Wisp

**An in-process headless browser and Rust automation SDK powered by [Servo](https://github.com/servo/servo).**

Embed a browser in your Rust application to load dynamic pages, wait for content, fill forms and read the results as Markdown or typed Rust structs. The default runtime needs no Chromium installation, separate browser process or CDP connection.

**English** · [中文](README_CN.md) · [Source](crates/wisp) · [SDK guide](.agents/skills/wisp/SKILL.md) · [Architecture](docs/PROJECT.md) · [AGPL-3.0-only](LICENSE)

> **Current version:** `main` uses Servo 0.9.0. The SDK lives in [crates/wisp](crates/wisp). Cargo manages dependencies and tests.

## Automate a dynamic page

For a product search, enter a keyword, click Search, wait for prices to appear and extract the name, price and link from each product card. Servo runs JavaScript, builds the DOM and computes layout. Wisp exposes these operations through matching synchronous and asynchronous Rust APIs.

| Task | SDK |
| --- | --- |
| Read a document | `read` returns the title, visible text, Markdown and semantic nodes. Use `read_when` to wait for all required text. |
| Interact with a page | Locate elements with `by_placeholder`, `button` or CSS, use `fill` and `click`, then `wait` for a result. |
| Extract typed data | Define fields with `#[derive(Extract)]` and collect rows with `select_all`. |
| Give an AI agent page context | Use `snapshot` for semantic content and actionable elements. Refresh it after the page changes. |
| Read a batch | Use `read_many` and handle each result in input order. |

## Quick start

Install [wisp-browser](https://crates.io/crates/wisp-browser) in your application:

```sh
cargo add wisp-browser
```

The package name is `wisp-browser`; import the library as `wisp`. This example reads a page from a local HTTP server:

```rust
use wisp::Browser;

fn main() -> wisp::Result<()> {
    let browser = Browser::new()?;
    let doc = browser.read("http://127.0.0.1:8080/")?;
    println!("{}\n{}", doc.title, doc.markdown);
    Ok(())
}
```

The package contains patched engine sources and a separate lockfile. No repository checkout, workspace patches or preparation scripts are needed in your project. The first build requires stable Rust, [native Servo prerequisites](https://book.servo.org/building/building.html) and network access for uncached dependencies. The engine compiles in release mode even for debug applications. Expect a substantial first build.

The [standalone example](release/smoke.rs) serves its own loopback page and checks document reads, structured extraction, JavaScript and HTTP status. For source development see [contributing](CONTRIBUTING.md) and [release packaging](docs/RELEASING.md).

## Runtime and isolation

- Reuse one `Browser` per process. Start with `Browser::new()` for synchronous calls or `Browser::spawn()` for asynchronous calls. Operations on a page run in order; independent pages can overlap network waits.
- Pages share origin-scoped state. For independent stores, build the optional worker with `cargo install --locked wisp-browser --bin wisp-worker`. Process separation is not a security sandbox. See the [security scope](docs/SECURITY_SCOPE.md).
- Software rendering supports layout and input hit testing. The SDK does not expose screenshots.

## Performance and validation

In a [local replay with 117 product photographs](docs/IMAGE_BENCHMARK.md), peak RSS fell 7.4–16.8% for three concurrent pages. Throughput varied by layout. Two seconds after closing three apparel pages, the worker retained about 162 MiB more. Measure both peak and post-close memory when sizing a batch.

[Validation history](docs/PROGRESS.md) · [Test methods](labs/servo-headless/README.md) · [Open issues](docs/NEXT.md)

## License and history

Wisp is licensed under [AGPL-3.0-only](LICENSE). Servo and its dependencies retain their respective licenses. The former engine has been removed from the source tree. See [licensing and attribution](LICENSING.md).
