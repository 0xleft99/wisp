# Wisp — headless browser automation in Rust

[中文](README_CN.md) · [Architecture](docs/PROJECT.md) · [Validation](docs/PROGRESS.md)

Wisp embeds Servo 0.9.0 in the application process. The Rust SDK drives real WebViews without a desktop window, browser daemon or CDP connection. Inspect documents through JavaScript, visible text, Markdown and structured nodes. The software rendering context supports layout and input hit testing; Wisp does not expose screenshots.

## Run locally

Use the [Servo build prerequisites](https://book.servo.org/building/building.html) for your platform. The first release build compiles native dependencies including SpiderMonkey. The active workspace does not build Zig or V8.

```sh
cargo test --release --locked --workspace
cargo run --release --locked -p wisp-servo-headless -- 100
```

Both commands use synthetic documents. For local development add a path dependency on `crates/wisp`.

```rust
use wisp::Browser;

fn read(url: &str) -> wisp::Result<String> {
    let browser = Browser::launch()?;
    browser.open(url)?;
    browser.wait_selector("main", 5_000)?;
    browser.markdown()
}
```

Use `Browser::spawn()?` for handles with awaitable operations, or call `.block()` on a task. Initialize the browser once per process. A second owner returns Busy; after the final owner is dropped, another launch returns Closed. Keep the browser for the application lifetime. Use `new_page()` for multiple pages sharing the same origin-scoped storage. Close a page explicitly or drop its last handle.

## API and limits

- `evaluate::<T>()` accepts a JavaScript **expression**, awaits Promise settlement, and decodes JSON-compatible results. Wrap statements in an immediately invoked function. Undefined maps to JSON null.
- `find()` accepts CSS, text, placeholder or role locators. `document()` returns a best-effort main-document snapshot; semantic nodes are not the OS accessibility tree.
- `page_result()` describes DOM content only, not HTTP success. `session().get()` executes an explicit Fetch in the document, subject to browser policies. It does not retrieve the navigation response.
- The [old SDK path](sdk/lightpanda/README.md) forwards to this SDK. This is not a drop-in replacement for every historical API. Protocol-only sessions, old C ABI, tracing, network rewriting and legacy CLI modes are not provided by the workspace.

Read [security scope](docs/SECURITY_SCOPE.md) before loading untrusted content. The in-process runtime is not a sandbox.

## License and provenance

[AGPL-3.0-only](LICENSE). Servo and its dependencies retain their respective licenses. Historical Zig sources based on Lightpanda remain in the repository with their original notices, outside the supported Rust build.
