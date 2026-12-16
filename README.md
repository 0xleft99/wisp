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

### Main-document HTTP status

This workspace already enables the [Servo network observer](vendor/servo-net-traits/README.md). To embed Wisp in a separate Cargo workspace, add the dependency to the application manifest and the patch to the **workspace root**. Paths below assume a sibling Wisp checkout. Cargo does not propagate dependency-level patches.

```toml
[dependencies]
wisp = { path = "../wisp/crates/wisp" }

[patch.crates-io]
servo-net-traits = { path = "../wisp/vendor/servo-net-traits" }
```

`open_result()` navigates and classifies in one queued operation. `last_nav()?.status` is the observed HTTP code, not a synthetic 200. Without the patch or a matching response, HTTP(S) classification is `Unverified` and the status is `None`. Reading these values does not repeat the request.

```rust
use wisp::Browser;

fn read(browser: &Browser, url: &str, required: &[&str]) -> wisp::Result<Option<String>> {
    let read = browser.open_document(url, required)?;
    Ok(read.document.map(|doc| doc.markdown))
}
```

For a package page, pass the expected package name, installation text and README marker as `required`. Wisp waits for all of them in **one visible snapshot**. Matching ignores ASCII case and collapses whitespace. An empty slice requests an immediate snapshot after load. Check `read.nav` and `read.outcome` for diagnostics: an HTTP refusal or challenge returns no document, and missing text at the shared deadline returns a timeout. No request is replayed.

Use `Browser::spawn()?` for handles with awaitable operations, or call `.block()` on a task. Initialize the browser once per process. A second owner returns Busy; after the final owner is dropped, another launch returns Closed. Keep the browser for the application lifetime. Use `new_page()` for multiple pages sharing the same origin-scoped storage. Close a page explicitly or drop its last handle.

## API and limits

- `evaluate::<T>()` accepts a JavaScript **expression**, awaits Promise settlement, and decodes JSON-compatible results. Wrap statements in an immediately invoked function. Undefined maps to JSON null.
- `find()` accepts CSS, text, placeholder or role locators. `document()` returns a best-effort main-document snapshot; semantic nodes are not the OS accessibility tree.
- `page_result()` combines the main response with a fresh DOM check. For applications that hydrate later, wait for the intended element before rechecking an empty document. `session().get()` executes an explicit Fetch in the document, subject to browser policies. It does not retrieve the navigation response.
- The [old SDK path](sdk/lightpanda/README.md) forwards to this SDK. This is not a drop-in replacement for every historical API. Protocol-only sessions, old C ABI, tracing, network rewriting and legacy CLI modes are not provided by the workspace.

Read [security scope](docs/SECURITY_SCOPE.md) before loading untrusted content. The in-process runtime is not a sandbox.

## License and provenance

[AGPL-3.0-only](LICENSE). Servo and its dependencies retain their respective licenses. Historical Zig sources based on Lightpanda remain in the repository with their original notices, outside the supported Rust build.
