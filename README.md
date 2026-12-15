<h1 align="center">Wisp</h1>

<p align="center">
  <strong>An in-process headless browser engine and Rust automation SDK built on <a href="https://github.com/lightpanda-io/browser">Lightpanda</a>.</strong><br>
  Link a Zig + V8 browser engine directly into your process — no Chromium, no subprocesses, no CDP roundtrip overhead.
</p>

<p align="center">
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-AGPL--3.0-blue.svg" alt="License: AGPL-3.0"></a>
  <img src="https://img.shields.io/badge/zig-0.16.0-f7a41d.svg" alt="Zig 0.16.0">
  <img src="https://img.shields.io/badge/rust-2021-dea584.svg" alt="Rust 2021">
  <img src="https://img.shields.io/badge/platform-Linux%20%7C%20macOS%20%7C%20WSL2-lightgrey.svg" alt="Platforms: Linux, macOS, WSL2">
</p>

<p align="center">
  <strong>English</strong> | <a href="README_CN.md">中文</a>
</p>

---

## Overview

**Wisp** extends the [Lightpanda Browser](https://github.com/lightpanda-io/browser) (a lightweight headless browser written from scratch in Zig with V8, BoringSSL, libcurl, and html5ever) into an **embeddable, in-process browser engine** (`liblightpanda`) paired with a high-level **Rust SDK** (`sdk/lightpanda`).

Instead of spawning heavy Chromium instances and driving them over WebSockets, your application links the browser kernel directly via a C ABI (`lightpanda.h`). You keep Lightpanda's low memory footprint and native execution speed, while gaining engine-level TLS/HTTP2 & browser fingerprinting, protocol-mode HTTP sessions, request interception, timeline tracing, multi-process fleet isolation, and full standalone CLI support (`fetch`, `serve`, `mcp`, `agent`).

## Key Features

- **In-Process Engine & Rust SDK (`wisp`)**
  - Compiles the Zig browser engine into a shared library (`liblightpanda`) with a C ABI (`sdk/lightpanda/include/lightpanda.h`) — zero browser subprocesses or CDP serialization overhead.
  - Ergonomic sync (`Browser`) and async (`AsyncBrowser` via `Browser::spawn()`, supporting `.await` with Tokio or `.block()` without an async runtime) APIs.
  - Multi-mode linking (`auto`, `system`, `bundled`) so multiple Rust services on one host can share a single prebuilt `liblightpanda.so` without installing Zig.

- **Protocol Mode, `Hub`, and `Fleet` Concurrency**
  - **Protocol Mode (`Session::protocol()`)**: Direct HTTP requests backed by the engine's BoringSSL TLS stack, HTTP/2 profile, proxy, and cookie jar — no page JS overhead until you need it. Execute an HTML response body on demand with `play()` / `play_until()` and immediately drop the document while preserving cookies.
  - **Shared Engine (`Hub`)**: Reuse a single V8 isolate and cookie jar across handlers and tabs (`Hub::get().session("app")?.tab("login")`).
  - **Multi-Process Isolation (`Fleet` + `wisp-worker`)**: Run independent OS worker processes per business or fingerprint profile (`Fleet::business`), isolating process-global state (fingerprint snapshot, timezone, HTTP/2 settings) for true parallel execution.

- **Engine-Level TLS, HTTP/2 & Browser Fingerprinting**
  - **TLS & HTTP/2 Impersonation**: Chrome-shaped TLS ClientHello via BoringSSL + libcurl (`X25519MLKEM768` hybrid key share, Chrome cipher suites and signature algorithms, GREASE, ECH GREASE, ALPS for `h2`, Brotli certificate compression, `zstd` Accept-Encoding, and Chrome Akamai HTTP/2 `SETTINGS` / `WINDOW_UPDATE` / pseudo-header order).
  - **Native Fingerprint Overlay**: Implemented directly in the Rust/Zig engine layer rather than injected JS scripts — covers `Navigator`, `NavigatorUAData`, `Sec-Ch-Ua*`, `Screen`, `Viewport`, `Timezone`/`Locale`, `Plugins`, `WebGL`, deterministic seeded `Canvas` 2D noise, `AudioContext`/`OfflineAudioContext`, `RTCPeerConnection`, and Chrome-compatible Web API surfaces.
  - **Typed Rust Builder & CLI Support**: Feature-gated presets (`fp-win`, `fp-mac`, `fp-linux`, `fp-all`), CLI `--fingerprint <PATH>`, and CDP `LP.setFingerprint` / `LP.clearFingerprint` / `LP.getFingerprint`.

- **Network Interception, Tracing & Media Capture**
  - **Request Hooks (`page.hook(...)`)**: Match by glob, JS-style regex, or exact URL to `listen`, `modify`, `fulfill`, `pause` (`wait_pending` → `resume` / `reply` / `fail_request`), or `abort` XHR, Fetch, Document, Script, Image, and Media requests.
  - **Timeline Tracing (`page.trace()`)**: Structured JSON capture of HTTP traffic, JS environment property reads (`env().was_read("navigator.userAgent")`), script events, failures, and media assets, with URL glob queries and `dump_to_dir` export.
  - **WebSocket / SSE & Media Extraction**: Observe in-page `WebSocket` and `EventSource` frames (`streams()`, `wait_ws`, `wait_sse`), extract `<img>` / `<canvas>` PNG / `<audio>` / `<video>` bytes directly, and run authenticated `fetch_bytes` / `download`.

- **Automation, Typed Page Calls, `JsRpc` & Optional Vision**
  - Locators (`By`, CSS, `text=`, `@attr=`, `xpath:`, `role:`, shadow-DOM pierce, iframes), trusted input actions, pointer drags/sliders (`slide`, `drag_by`, `drag_onto`), rich waits (`wait_visible`, `wait_clickable`, `wait_stable`, etc.), and persistent `user_data` session profiles.
  - Typed `Call` builder for invoking page JS functions and watching XHR, `wisp::js!()` script embedding (with `external-js` hot-reload), built-in HTTP/HTTPS/WS/WSS `JsRpc` server, and an optional `vision` feature for image/slider-gap analysis.

- **Full Standalone CLI**
  - Retains and extends Lightpanda's CLI modes: `fetch` (HTML, Markdown, PNG, semantic tree, JSON), `serve` (CDP & WebDriver BiDi), `mcp` (Model Context Protocol over stdio or multi-session HTTP), `agent`, and `run`.

## Architecture

```text
┌───────────────────────────────────────────────────────────────────────┐
│                         Your Rust Application                         │
│   Browser / AsyncBrowser  │  Session (Protocol)  │  Hub  │  Fleet     │
└───────────────────────────┴──────────────────────┴───────┴────────────┘
                                     │
                     C ABI (sdk/lightpanda/include/lightpanda.h)
                                     │
┌────────────────────────────────────▼──────────────────────────────────┐
│                     liblightpanda (src/embed.zig)                     │
├────────────────────┬───────────────────────┬──────────────────────────┤
│   Browser Engine   │     Network Stack     │     Rust Native Crates   │
│  • V8 JS Engine    │  • libcurl + BoringSSL│  • html5ever (HTML)      │
│  • DOM / Web APIs  │  • TLS & H2 Profile   │  • fingerprint (overlay) │
│  • Canvas / WebGL  │  • Request Hooks      │  • render (PNG / PDF)    │
│  • Audio / WebRTC  │  • Cookie Jar / Proxy │                          │
└────────────────────┴───────────────────────┴──────────────────────────┘
```

## Quick Start (Rust SDK)

### Headless browser Core

Core supports JavaScript, CSS, iframe and Worker execution, DOM geometry and semantic extraction without a GUI. Audio and video downloads are off by default. Use `--load-resources none` or Rust `Resources::none()` for constrained navigation.

```sh
make download-v8
zig build install lib -Dprofile=core -Doptimize=ReleaseSmall --prefix zig-out/core
LIGHTPANDA_ENGINE=system LIGHTPANDA_LIB_DIR="$PWD/zig-out/core/lib" \
  cargo run --manifest-path sdk/lightpanda/Cargo.toml --no-default-features \
  --features system --example browser_environment -- --cli "$PWD/zig-out/core/bin/lightpanda"
```

The local example checks document content, a button interaction, CSS, frame and worker messages, and HTTP error classification. Add `--stress` for 100 navigations. Use `-Dprofile=full` for server modes and PNG/PDF document export. See [architecture](docs/PROJECT.md) and [test boundaries](docs/SECURITY_SCOPE.md).

### Page outcomes and local checks

`fetch --json --dump markdown` returns `page_result` alongside `http_status`, `error` and `content`. Use `--fail-on-http-error` if HTTP 4xx/5xx should produce a nonzero exit. The exit status alone cannot identify a document.

```rust
use wisp::{Browser, PageResult};

fn read(browser: &mut Browser, url: &str) -> wisp::Result<Option<String>> {
    match browser.open_result(url)? {
        PageResult::Content => Ok(Some(browser.body_text()?)),
        PageResult::Empty => Ok(None),
        outcome => {
            eprintln!("Document unavailable: {outcome:?}");
            Ok(None)
        }
    }
}
```

For applications that hydrate after load, wait for the expected element and call `page_result()` again after an empty result. Do not retry challenge or denial pages. Add `--environment --stress` to the local example above to test the browser APIs, service-worker reload and 100 document navigations. See [feature limits](docs/PROJECT.md).

### 1. Add the dependency

```toml
[dependencies]
wisp = { git = "https://github.com/0xleft99/wisp" }
# Or from a local checkout:
# wisp = { path = "sdk/lightpanda" }
```

By default, `wisp` enables `fp-win`, `auto`, `tokio`, `vision`, and `jsrpc`. Enable additional OS fingerprint presets as needed:

```toml
wisp = { git = "https://github.com/0xleft99/wisp", features = ["fp-all"] }
```

### 2. Basic in-process automation

```rust
use wisp::{json, Browser};

fn main() -> Result<(), wisp::Error> {
    // Defaults: chrome-win + zh-CN + 10s wait timeout
    let mut page = Browser::launch()?;
    page.open("https://example.com")?;
    page.add_cookies("example.com", json!({
        "sid": "1",
        "uid": 10001,
    }))?;
    println!("Title: {}", page.title()?);
    Ok(())
}
```

### 3. Async handle & request interception

`Browser` has V8 thread affinity and stays on the thread that created it. Use `Browser::spawn()` to get a `Send` `AsyncBrowser` handle (works with `.await` on Tokio or `.block()` with no runtime):

```rust
use wisp::Browser;

fn main() -> Result<(), wisp::Error> {
    let page = Browser::spawn()?;
    page.open("https://example.com").block()?;
    page.hook(r"oid=\d+").regex().pause().add().block()?;

    let req = page.wait_pending(3_000).block()?;
    page.resume(req.id).add_header("X-Custom", "1").send().block()?;
    println!("Title: {}", page.title().block()?);
    Ok(())
}
```

### 4. Engine-level fingerprinting

```rust
use wisp::{Browser, Canvas, Fingerprint, Viewport, Webgl};

let mut page = Browser::launch()?;
page.set_fingerprint(
    Fingerprint::chrome_win()
        .en_us()
        .viewport(Viewport::fhd())
        .hardware_concurrency(16)
        .webgl(Webgl::nvidia_rtx_4070())
        .canvas(Canvas::new(42, 2)),
)?;
```

Available locale helpers: `.zh_cn()`, `.zh_tw()`, `.en_us()`, `.en_gb()`, `.ja_jp()`, `.ko_kr()`, or raw JSON via `Fingerprint::json(...)`.

### 5. Protocol mode & multi-process `Fleet`

Use `Session::protocol()` when the hot path is HTTP with a browser TLS/HTTP2 fingerprint and shared cookie jar, executing HTML only when needed:

```rust
use wisp::{json, PlayUntil, Session};

let mut s = Session::protocol()?;
let home = s.get("https://example.com/")?;
if home.status != 200 {
    // Run the fetched HTML body with images/css/iframes/workers disabled,
    // wait for a cookie, then drop the document while keeping the jar.
    s.play_until(&home, PlayUntil::cookie("sid"))?;
}

let token = s
    .req("POST", "https://api.example.com/auth")
    .json(&json!({ "id": "1" }))
    .send()?
    .json()?;
```

For concurrent workloads requiring separate fingerprints, timezones, or HTTP/2 profiles, use `Fleet` (one OS worker process per business):

```rust
use wisp::{json, BusinessOpts, Fingerprint, Fleet};

fn main() {
    if wisp::enter_worker() {
        return;
    }

    let fleet = Fleet::new();
    let shop = fleet.business("shop", BusinessOpts::default()).unwrap();
    let pay = fleet
        .business(
            "pay",
            BusinessOpts::default().fingerprint(Fingerprint::chrome_win_rtx3060()),
        )
        .unwrap();

    shop.add_cookies("shop.example", json!({ "sid": "shop" })).unwrap();
    assert!(!pay.cookies().unwrap().contains("shop"));
}
```

### 6. Timeline tracing & `JsRpc`

```rust
// Timeline tracing: audit HTTP traffic and JS environment property reads
let mut page = Browser::builder().fingerprint(Fingerprint::chrome_win()).launch()?;
page.trace().enable()?;
page.open("https://example.com/login")?;
let token = page.trace().request("**/login")?.json("data.token")?;
assert!(page.trace().env().was_read("navigator.userAgent"));

// Built-in JsRpc over HTTP / HTTPS / WS / WSS
page.serve_jsrpc("127.0.0.1:12080")?;
page.jsrpc_action("demo", "add", "function (param) { return param + 1; }")?;
page.pump(0)?;
```

For the full Rust API guide (locators, `Call`, `wisp::js!`, `Hub`, downloads, `vision`, compile modes), see [sdk/lightpanda/README.md](sdk/lightpanda/README.md).

## Engine Linking Modes

Multiple Rust projects on the same machine can share a single compiled `liblightpanda` kernel without rebuilding Zig:

| Mode | Behavior |
| :--- | :--- |
| `auto` *(default)* | Links an existing `liblightpanda` on the machine if found; otherwise downloads/builds it. |
| `system` | Rust-only build. Links an existing kernel and fails if none is installed. |
| `bundled` | Always builds or downloads `liblightpanda` and copies it next to the output binary. |

Configure via Cargo features or environment variables:

```bash
export LIGHTPANDA_ENGINE=system
export LIGHTPANDA_LIB_DIR=/usr/local/lib
```

When using prebuilt GitHub Release archives (`sdk-v*` tags built by `.github/workflows/sdk-lib.yml`), downstream crates download `lightpanda-{arch}-{os}.zip` automatically in `build.rs` — **end users do not need Zig installed**. Override with `LIGHTPANDA_DOWNLOAD_BASE`, `LIGHTPANDA_SDK_TAG`, or `LIGHTPANDA_FORCE_SOURCE=1`.

## Standalone CLI

The Zig binary also works directly from the command line:

```bash
# Fetch a page as HTML, Markdown, PNG, or semantic tree
./zig-out/bin/lightpanda fetch --dump markdown https://example.com

# Fetch with an engine-level fingerprint JSON profile
./zig-out/bin/lightpanda fetch --fingerprint profile.json --dump html https://example.com

# Start a CDP / WebDriver BiDi server
./zig-out/bin/lightpanda serve --host 127.0.0.1 --port 9222

# Start an MCP server (stdio by default, or HTTP with per-client session isolation)
./zig-out/bin/lightpanda mcp --port 9223

# Run the built-in AI browsing agent or replay a saved script
./zig-out/bin/lightpanda agent --task "extract top headlines from news.ycombinator.com"
./zig-out/bin/lightpanda run session.js
```

## Building from Source

### Prerequisites

- **Zig** `0.16.0` (see `minimum_zig_version` in [build.zig.zon](build.zig.zon))
- **Rust** toolchain (`cargo`, `rustc`)
- **Linux (Debian/Ubuntu)**:
  ```bash
  sudo apt install xz-utils ca-certificates pkg-config libglib2.0-dev clang make curl git
  ```
- **macOS**:
  ```bash
  brew install cmake
  ```
- **Nix**:
  ```bash
  nix develop
  ```

### Fetch prebuilt V8 & build

Run `make download-v8` once first to fetch the prebuilt V8 archive into `.lp-cache/` (skipping a 10+ minute V8 source build):

```bash
make download-v8

# Build the shared library for the Rust SDK (ReleaseFast)
zig build lib -Doptimize=ReleaseFast

# Build the standalone CLI binary (with embedded V8 snapshot)
make build          # ReleaseFast
make build-dev      # Debug
```

### Run tests

```bash
# Zig engine unit tests (memory leaks fail debug builds)
make test
make test F="server"
TEST_FILTER="WebApi: #selector_all" make test

# Check Zig formatting
zig fmt --check ./*.zig ./**/*.zig

# Rust SDK tests
cargo test --release --manifest-path sdk/lightpanda/Cargo.toml
```

## Repository Layout

| Path | Description |
| :--- | :--- |
| `src/` | Core Zig headless browser engine, CLI, CDP/BiDi server, MCP server, and agent |
| `src/embed.zig` | In-process C ABI (`liblightpanda`) exported for the Rust SDK |
| `src/browser/fingerprint.zig` | Zig view of the engine-level fingerprint overlay |
| `src/network/TlsFingerprint.zig` | Chrome-shaped BoringSSL TLS ClientHello & HTTP/2 settings |
| `src/network/net_hook.zig` | Request interception engine (`listen`, `modify`, `fulfill`, `pause`, `abort`) |
| `src/rust/` | Native Rust static libraries (`html5ever`, `fingerprint`, `render`, `ffi`) |
| `sdk/lightpanda/` | `wisp` Rust SDK crate, `wisp-worker` binary, C header (`include/lightpanda.h`), examples, and tests |
| `orderfile/` | Linker orderfile tooling for startup/code-layout optimization |

## Platform Support & Notes

- **Supported targets**: Linux (`x86_64`, `aarch64`), macOS (`aarch64`, `x86_64`), and Windows via **WSL2**.
- **Windows native**: Not supported because there is no official native Windows prebuilt `libc_v8`. Build and run inside WSL2.
- **Linux binaries**: Linked against `glibc` (use a glibc-based container such as `debian:bookworm-slim` or `ubuntu:24.04` rather than musl/Alpine).
- **Thread & process model**: V8 isolates have thread affinity — keep a sync `Browser` on its creating thread, or use `Browser::spawn()` / `Hub` / `Fleet`. Because fingerprint snapshots, timezone, and HTTP/2 profiles are process-global in the engine, use `Fleet` when running multiple distinct fingerprints concurrently.
- **Not a Chrome wrapper**: Wisp is a standalone in-process engine. It does not attach to an existing Chrome process, copy Chrome user-data directories, or load Chrome extensions.

## Acknowledgments & License

Wisp is built on [Lightpanda Browser](https://github.com/lightpanda-io/browser) by Selecy SAS, and relies on [V8](https://v8.dev/), [BoringSSL](https://boringssl.googlesource.com/boringssl/), [libcurl](https://curl.se/libcurl/), and [html5ever](https://github.com/servo/html5ever).

Licensed under the **GNU Affero General Public License v3.0** ([LICENSE](LICENSE) / [LICENSING.md](LICENSING.md)).
