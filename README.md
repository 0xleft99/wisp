# Wisp

**An in-process headless browser and Rust automation SDK powered by [Servo](https://github.com/servo/servo).**

Embed a browser in your Rust application to load dynamic pages, wait for content, fill forms and read the results as Markdown or typed Rust structs. The default runtime needs no Chromium installation, separate browser process or CDP connection.

**English** · [中文](README_CN.md) · [Source](https://github.com/0xleft99/wisp/tree/codex/servo-headless) · [SDK guide](https://github.com/0xleft99/wisp/blob/codex/servo-headless/.agents/skills/wisp/SKILL.md) · [Architecture](https://github.com/0xleft99/wisp/blob/codex/servo-headless/docs/PROJECT.md) · [AGPL-3.0-only](LICENSE)

> **Active branch: [`codex/servo-headless`](https://github.com/0xleft99/wisp/tree/codex/servo-headless)**. Servo is the only maintained engine. The default branch, `main`, still contains the legacy source. Use the checkout command below to build the Servo version.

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

Install Rust with edition 2024 support, Python 3.9+, `patch` and the [native Servo build prerequisites](https://book.servo.org/building/building.html). The first build compiles native dependencies including SpiderMonkey.

```sh
git clone --branch codex/servo-headless https://github.com/0xleft99/wisp.git
cd wisp
python3 vendor/kernel/prepare.py --fetch
cargo run --release --locked -p wisp --example catalog -- win sync
```

The [catalog example](https://github.com/0xleft99/wisp/blob/codex/servo-headless/crates/wisp/examples/catalog/main.rs) starts a local HTTP server and prints two products, stock and a quote. No account is required. Replace `sync` with `async` to run the same workflow asynchronously.

`prepare.py --fetch` downloads missing archives for four pinned dependencies, verifies them and applies the [kernel patches](https://github.com/0xleft99/wisp/blob/codex/servo-headless/vendor/kernel/README.md). Omit `--fetch` if the archives are cached. To run the workspace tests and 100 local navigations:

```sh
cargo test --release --locked --workspace
cargo run --release --locked -p wisp-servo-headless -- 100
```

## Embed the SDK

### Main-document HTTP status

Wisp uses a [native response observer](https://github.com/0xleft99/wisp/blob/codex/servo-headless/vendor/servo-net-traits/README.md) to verify the main document's HTTP status. A completed load alone does not establish success.

The paths below assume a sibling Wisp checkout prepared as above. Add `wisp` to the application manifest and all five patches to the **workspace root**. Cargo does not inherit patches from dependencies.

```toml
[dependencies]
wisp = { path = "../wisp/crates/wisp" }

[patch.crates-io]
servo-net-traits = { path = "../wisp/vendor/servo-net-traits" }
servo-pixels = { path = "../wisp/.lp-cache/kernel-0.9.0-planes/servo-pixels" }
servo-paint-api = { path = "../wisp/.lp-cache/kernel-0.9.0-planes/servo-paint-api" }
servo-net = { path = "../wisp/.lp-cache/kernel-0.9.0-planes/servo-net" }
servo-paint = { path = "../wisp/.lp-cache/kernel-0.9.0-planes/servo-paint" }
```

## Runtime and isolation

- Reuse one `Browser` per process. Start with `Browser::new()` for synchronous calls or `Browser::spawn()` for asynchronous calls. Operations on a page run in order; independent pages can overlap network waits.
- Pages share origin-scoped state. For independent stores, build the optional worker with `cargo build --release --locked -p wisp --bin wisp-worker`. Process separation is not a security sandbox. See the [security scope](https://github.com/0xleft99/wisp/blob/codex/servo-headless/docs/SECURITY_SCOPE.md).
- Software rendering supports layout and input hit testing. The SDK does not expose screenshots.

## Performance and validation

In a [local replay with 117 product photographs](https://github.com/0xleft99/wisp/blob/codex/servo-headless/docs/IMAGE_BENCHMARK.md), peak RSS fell 7.4–16.8% for three concurrent pages. Throughput varied by layout. Two seconds after closing three apparel pages, the worker retained about 162 MiB more. Measure both peak and post-close memory when sizing a batch.

[Validation history](https://github.com/0xleft99/wisp/blob/codex/servo-headless/docs/PROGRESS.md) · [Test methods](https://github.com/0xleft99/wisp/blob/codex/servo-headless/labs/servo-headless/README.md) · [Open issues](https://github.com/0xleft99/wisp/blob/codex/servo-headless/docs/NEXT.md)

## License and history

Wisp is licensed under [AGPL-3.0-only](LICENSE). Servo and its dependencies retain their respective licenses. The earlier Lightpanda-based implementation is no longer maintained. Its historical sources retain their original notices and are not built by the Servo workspace.
