# wisp

Rust crate that **links** the Lightpanda (Zig) engine as a shared library.
Your automation code calls the engine in-process. It does not spawn or embed
`lightpanda.exe`.

```toml
[dependencies]
wisp = { path = "sdk/lightpanda" }  # auto: link the server kernel if present
```

```rust
use wisp::{json, Browser};

fn main() -> Result<(), wisp::Error> {
    // chrome-win + zh-CN + 10s. Extra options: Browser::defaults().observe(true).launch()
    let mut page = Browser::launch()?;
    page.open("https://example.com")?;
    page.add_cookies("example.com", json!({
        "sid": "1",
        "uid": 3512345678901_i64,
        "extra": {"vip": 1},
    }))?;
    println!("{}", page.title()?);
    Ok(())
}
```

Login a test site (cookie jar + digital captcha image + form):

```rust
let mut page = Browser::launch()?;
page.add_cookies("test.example.com", json!({ "sid": "xxx", "token": "yyy" }))?;
page.open("https://test.example.com/login")?;
page.fill("#username", "user")?;
page.fill("#password", "pass")?;
let png = page.image_bytes("#captcha-img")?; // or page.save_image("#captcha-img", "captcha.png")
page.fill("#captcha", &your_ocr(&png))?;
page.click("button[type=submit]")?;
```

Same calls, other thread (`.await` on tokio, or `.block()` — no runtime required):

```rust
let page = Browser::spawn()?;
page.open("https://example.com").block()?;
page.hook(r"oid=\d+").regex().pause().add().block()?;
let req = page.wait_pending(3_000).block()?;
page.resume(req.id).add_header("X-Lp", "1").send().block()?;
let title = page.title().block()?;
```

Each `Browser` is one session: cookie jar, `localStorage` / `sessionStorage`,
proxy and extra headers are isolated. Fingerprint is stored per instance
and re-applied on each call (the engine overlay is still process-wide, so do
not interleave two `Browser`s on one thread).

Typed fingerprint (IDE completion). Start from a preset, then chain one
field or many. Enums for language / timezone / locale / GPU / screen;
`From<&str>` still accepts a raw IANA tag.

Fingerprints are **feature-gated**. Default is Windows only (`fp-win`): Mac /
Linux GPU strings are not compiled in.

```toml
wisp = { path = "sdk/lightpanda" }                    # Windows
wisp = { path = "sdk/lightpanda", features = ["fp-mac"] }
wisp = { path = "sdk/lightpanda", features = ["fp-all"] }
```

```rust
use wisp::{Canvas, Fingerprint, Screen, Viewport, Webgl};

page.set_fingerprint(Fingerprint::chrome_win().zh_cn())?;
page.set_fingerprint(Fingerprint::chrome_win_rtx4070())?;
page.set_fingerprint(Fingerprint::chrome_win_random())?;
page.set_fingerprint(
    Fingerprint::chrome_win()
        .zh_cn()
        .hardware_concurrency(16)
        .webgl(Webgl::nvidia_rtx_4070())
        .canvas(Canvas::new(42, 2)),
)?;
```

With `fp-mac` / `fp-linux`: `chrome_mac_m4()`, `chrome_linux_nvidia()`, …
Locale bundles: `.zh_cn()` `.zh_tw()` `.en_us()` `.en_gb()` `.ja_jp()`
`.ko_kr()`. Raw JSON remains `Fingerprint::json(...)`.

`Browser` must stay on the thread that created it (V8 isolate affinity).
`Browser::spawn()` / `builder().spawn()` returns an `AsyncBrowser` handle
(`Send`): work runs on a worker thread. Use `.await` or `.block()`.

Cookies: header string, `json!({...})` / `cookies!({...})` (values may be
numbers or nested JSON), Chrome/Playwright cookie arrays, or
`load_cookies("cookies.json")`.

`drag(from, to)` is HTML5 drop. Pointer drag (sliders): `slide("#knob", 220.0)`
/ `drag_by("#el", dx, dy)` / `drag_onto("#piece", "#slot")`.

Concurrency: one `Browser` / `AsyncBrowser` is one engine thread (jobs queue).
Several sites at once: `Browser::pool(4)`, fire the futures, then `join_all`.
Do not run two sync `Browser`s on the same thread.

Locators complete in the IDE. Keep raw JS out of app code:

```rust
use wisp::{By, Fingerprint, Viewport};

page.set_fingerprint(Fingerprint::chrome_win().zh_cn().viewport(Viewport::fhd()))?;
page.capture_alerts()?;
page.hook("*login*").xhr().fetch().listen().add()?;
page.fill_phone("13800138000")?;
page.click_texts(["获取验证码", "发送验证码"])?;
page.click_any(["登录", "button[type=submit]"])?;
let view = page.view()?;
if view.has_captcha() {
    page.slide_any([".geetest_slider_button"], &[140.0])?;
}
```

A function that already exists on the page is a [`Call`](src/call.rs). The
options struct is yours, so the editor completes its fields. Callbacks and the
follow-up method are identifiers. The crate writes the script.

```rust
use serde::Serialize;
use wisp::{Browser, Call, Capture, XhrWatch};

#[derive(Serialize)]
struct Panel {
    #[serde(rename = "appId")]
    app_id: &'static str,
    style: &'static str,
}

let call = Call::new("Widget.create")
    .mount("#panel")
    .options(&Panel { app_id: "app", style: "popup" })
    .on("success", Capture::field("token", "token"))
    .then("show")
    .watch(XhrWatch::urls(["/api/v1"]).request("req").response("body"));
page.install(&call)?;
let body = page.slot("body")?;
```

A page script that has to stay JavaScript is a real `.js` file, so the editor
completes it. The file defines `function main(arg)`. `js!` is relative to the
Rust file. The default build embeds it. `--features external-js` reads the
file at runtime (`$WISP_JS_DIR`, beside the source, or next to the executable).

```rust
let probe = wisp::js!("page/probe.js");
page.eval_script(&probe, &serde_json::json!({"x": 12, "y": 40}))?;
```

[`JsRpc`](src/jsrpc.rs) (default feature `jsrpc`) answers calls by group and action. A plain port serves
HTTP and WebSocket. `bind_tls` serves HTTPS and WSS on that port. The URL
scheme selects the transport: `http`, `https`, `ws`, `wss`.

```rust
let rpc = wisp::JsRpc::bind("127.0.0.1:12080")?;
rpc.handle("demo", "echo", |param| Ok(param));
let value = wisp::jsrpc::call(&rpc.url("http"), "demo", "echo", &wisp::json!(1))?;
let value = wisp::jsrpc::call(&rpc.url("ws"), "demo", "echo", &wisp::json!(1))?;

page.serve_jsrpc("127.0.0.1:12080")?;
page.jsrpc_action("demo", "add", "function (param) { return param + 1; }")?;
page.pump(0)?;
```

`fill_phone` / `fill_sms` / `fill_password` resolve the field inside the crate.
`click_texts(["登录"])` and bare words in `click_any(["注册"])` are text locators;
`.suffix` / `button` stay CSS. `page.view()` returns typed `PageView`.
`By::phone()` / `By::placeholder("手机")` remain when you want an explicit locator.

`Browser` (this thread) and `AsyncBrowser` (`spawn()`, `Send`) expose the
same surface. Page actions (`click`, `fill`, `press`, `hover`, `select`,
`check` / `uncheck`, `scroll_by`, `scroll_into_view`, `set_file`,
`set_dialog`, `drag` / `drag_by` / `drag_onto`, `wait_selector`) resolve a
CSS selector and dispatch trusted events.
Coordinate mouse APIs remain for pointer paths. `eval` keeps string results;
`eval_json` always returns JSON and waits for a Promise. `open_with` sets a
per-call timeout and wait-until.

`fetch_bytes(url)` / `download(url, path)` GET a URL with this session's
cookies, extra headers and Referer — no need to stuff the URL into
`video.src` or `eval`. `download_urls` writes several addresses into a
directory. `session_json` / `restore_session` / `save_session` /
`load_session` persist cookies + storage (+ UA / fingerprint / proxy /
headers). Dropping a `Browser` and calling `Browser::new()` again is safe
(the V8 platform stays process-wide).

`dump()` still embeds media as `data:`. `trace.dump_to_dir(path)` writes
`dump.json` (sha + `file`, no base64) and `media/{sha}` beside it.

## Session, downloads, locators (not Chrome)

Lightpanda is an in-process engine. It does **not** attach to a running
Chrome, copy a Chrome user-data dir, or load Chrome extensions.

**Protocol mode** is HTTP with a browser fingerprint (TLS, UA, cookie jar).
It does not `goto` a live site. `Session::new()` is this mode. One isolate
per process (`Hub::protocol`); queue work on it — do not `launch()` per request.
Different businesses are a `Fleet`: one OS process each.

If a response body is HTML that must run (inline script, cookie write),
`play_until(&res, PlayUntil::cookie("sid"))` loads **that body** with
stylesheets, images, iframes and workers off, waits for that cookie or a
global function, then drops the document. The cookie jar stays.
`play(&res)` keeps the document when a later `eval` needs that page.
Need the host for cookie / XHR / `page.req` but not the live SPA?
`ensure_origin_html(url, "")` plays a stub. `ensure_origin` still fetches
the live page. Call `drop_page()` when you are done. The crate has no
site-specific wall list.

```rust
use wisp::{json, Hub, Session};

let mut s = Session::protocol()?; // == Session::new()
let home = s.get("https://example.com/")?;
if home.status != 200 {
    s.play(&home)?; // optional, generic
}
let token = s
    .req("POST", "https://api.example.com/auth")
    .json(&json!({"id": "1"}))
    .send()?
    .json()?;
let _ = token;

// concurrency: one isolate, many HTTP calls
let slot = Hub::get().protocol("api")?;
slot.browser().req("GET", "https://api.example.com/v1").send().block()?;
```

**Several businesses** do not share a process. The fingerprint snapshot,
`TZ` / `LANG`, and the HTTP/2 profile are process-global, so two slots in
one `Hub` take turns. `Fleet::business` starts one process
per name (protocol mode, 64MB heap, images / iframes / workers / stylesheets
off). Calls on one business queue in that process. Two businesses run at
the same time.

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

Ship `wisp-worker` next to the app, or set `WISP_WORKER_BIN`. Without that
binary, `Fleet` re-executes the current program and `enter_worker()` at the
top of `main` is what keeps the child from starting the app again.

**HTTP session** shares the engine cookie jar / proxy / extra headers with
`Browser` (TLS fingerprint included). No page JS until you `open` / `into_browser`:

```rust
use wisp::{json, Browser, Session};

let mut s = Session::new()?;
s.add_cookies("example.com", json!({ "sid": "1" }))?;
let res = s.get("https://example.com/")?;
assert!(res.ok);
println!("{}", res.html().title());
let mut page = s.open("https://example.com/")?; // same jar
let again = page.http().get("https://example.com/account")?;
```

HTTP goes through the engine (cookie jar, TLS, H2). Do not add reqwest.
Need the page to look like a site? `Patch::site(url)` — typed, no Node. That only spoofs JS `location`; cookie and XHR still follow `page.url()`. Call `page.ensure_origin(url)` (live) or `page.ensure_origin_html(url, "")` (stub, no SPA) first when the SDK must write a real host cookie.

```rust
use wisp::{json, Patch};

// protocol: any method, same session as automation
let token = page
    .req("POST", "https://api.example.com/login")
    .json(&json!({"phone": "1", "code": "0000"}))
    .header("X-Requested-With", "XMLHttpRequest")
    .send()?
    .json()?;

page.req("PUT", "https://api.example.com/profile")
    .bearer(token["data"].as_str().unwrap_or(""))
    .json(&json!({"name": "x"}))
    .send()?;

// replay a captured spec (no Node)
page.http().send_json(&json!({
    "method": "PATCH",
    "url": "https://api.example.com/item/1",
    "headers": {"Content-Type": "application/json"},
    "body": "{\"ok\":true}"
}))?;

page.patch(
    Patch::site("https://www.tianyancha.com/login")
        .referrer("https://www.tianyancha.com/")
        .title("登录")
        .stealth(),
)?;
```


**Shared engine (`Hub`)** — do not launch a `Browser` per HTTP handler.
`Hub::get().session("gds")` reuses one worker + cookie jar. Extra `tab("info")`
is another page (same login, own DOM). A different session name is isolated.
Same fingerprint can run in parallel; different fingerprints share a process
overlay and are serialized.

```rust
use wisp::{json, Hub, SlotOpts, Fingerprint};

let hub = Hub::get();
let gds = hub.session("gds")?;
let login = gds.tab("login")?;   // login API
login.open("https://passport.example/login").block()?;
// … fill / captcha …

let info = hub.session("gds")?.tab("info")?; // later request, same jar
info.open("https://www.example/account").block()?;

let isolated = hub.session_with(
    "other-account",
    SlotOpts::default().fingerprint(Fingerprint::chrome_win_laptop()),
)?;
```

**User data dir** is Lightpanda's `{dir}/session.json` (cookies, storage, UA,
fingerprint, proxy, headers) — load on launch, save on drop:

```rust
let mut page = Browser::defaults().user_data("./lp-profile").launch()?;
```

**Downloads:** `set_download_dir(dir, Rename::Unique)` records page-triggered
attachments (`<a download>`, `Content-Disposition`). `downloads()` /
`wait_download`. `click_download` / `save_url` still HTTP-GET when the href is
`http(s)` / `data:`. There is no OS “Save as” dialog.

**Locators** (`ele` / `By`): CSS, `text=登录`, `@name=user`, `xpath://div`,
`role:button=提交`, plus relative (`parent` / `next` / visual above-below).
Open shadow roots are walked; closed roots are visible to CSS/actions via the
engine pierce (not to page JS). Same-origin iframes: `frame_selector`.
Cross-origin iframes stay a separate frame.

**Waits:** `wait_visible` / `wait_clickable` / `wait_hidden` / `wait_gone` /
`wait_stable` / `wait_files` / `wait_title` / `wait_url` / `wait_tab`, in
addition to `wait_selector` and `wait_script`.

**WS / SSE:** `observe(true)` or the first `streams()` call. Then `streams()`,
`wait_ws` / `wait_sse`. These are in-page `WebSocket` / `EventSource` frames,
not a Chrome DevTools tap.

**Proxy + context:** `proxy_auth(url, user, pass)` writes `http://user:pass@host`.
`context()` starts another runtime with the same fingerprint / UA / proxy /
headers and an empty jar. Fingerprint overlay is still process-wide — do not
interleave two `Browser`s on one thread.

**Navigation result:** `get(url)` → `Nav { ok, status, url, headers }` for the
document request (not a timeout-only `open`).

**Runtime:** `wisp::runtime()` → `{ os, arch, wsl, engine, version, engine_mode }`.
`engine_mode` is `bundled` (kernel compiled/copied with this crate) or
`system` (use the `liblightpanda` already on the server).
There is no official Windows native engine; use Linux / macOS / WSL.

`Browser` (this thread) and `AsyncBrowser` expose the same surface
(`.await` / `.block()`).

After that: `new_page` / `set_page` / `page_list` for extra top-level pages,
`frame_selector` / `set_frame` / `frame_list` for iframes, `hover` /
`click_at` / `screenshot`, cookies as `Cookie`, and `list_requests` /
`get_request` for the HTTP log (xhr/fetch include headers and bodies).

XHR/fetch hooks — `page.hook(url).regex().pause().add()` or
`Hook::pause(url).regex()`. Actions: `listen`, `modify`, `fulfill`,
`pause` (`wait_pending` then `resume` / `reply` / `fail_request`),
`abort`. `url` is glob (default), regex (JS-style), or exact. Default
`resource` is `xhr,fetch,document,script,image` for `listen`, and
`xhr,fetch` for rewrite/fulfill/pause/abort. `media` matches image+fetch.
Use `resource: "*"` to cover every HTTP type. Raw JSON (`add_hook`,
`hook_hits`, `request(id)`, …) still works.

Timeline (`trace`) is off until `enable`. Then dump a frozen JSON report
(`http` / `env` / `scripts` / `failures` / `media`) or query by URL glob
(`*` one segment, `**` across). `request` / `response` take the last match;
`requests` returns all. Missing fields are `ErrorKind::NotFound` and list
the URLs seen. `media` holds full canvas PNGs, `<img>` bytes, rendered
audio as WAV, and `<video>`/`<audio>` (or HTTP `image/*` `audio/*`
`video/*`) bodies as `data:` URLs — `trace.media()` and `MediaItem::decoded()`.
Dump keeps an 8MB prefix. To export the element buffer or the complete
file, use `medias()` / `media_bytes(selector)` / `media_file(selector)`
(up to 512MB); those calls do not change dump.

```rust
let mut page = Browser::builder().fingerprint(Fingerprint::chrome_win()).launch()?;
page.trace().enable()?;
page.open("https://example.com/login")?;
page.eval("window.myEncrypt()")?;
eprintln!("{}", page.trace().dump()?);
let token = page.trace().request("**/login")?.json("data.token")?;
assert_eq!(page.trace().response("**/login")?.status, 200);
assert!(page.trace().env().was_read("navigator.userAgent"));
```

`Trace` borrows the `Browser` — enable, navigate, then `let t = page.trace()`
to dump/query. Calling a JS function is `page.eval("window.fn()")`.

## How users get the engine (no Zig)

1. Push a tag `sdk-v0.1.0` (must match `Cargo.toml` version).
2. GitHub Actions (`.github/workflows/sdk-lib.yml`) builds Linux + macOS
   shared libraries and attaches `lightpanda-{arch}-{os}.zip` to that release.
3. Downstream `cargo add wisp` runs `build.rs`, which downloads the
   zip for the host and links it. **Users do not install Zig.**

Override the download if you host releases on a fork:

```bash
export LIGHTPANDA_DOWNLOAD_BASE=https://github.com/YOU/browser/releases/download
export LIGHTPANDA_SDK_TAG=sdk-v0.1.0
```

Or point at an already unpacked library:

```bash
export LIGHTPANDA_LIB_DIR=/path/to/dir-with-liblightpanda.so
```

## Compile modes (one kernel, many app crates)

Same `Browser::launch` / `shared` / `Hub` / `tab`. The switch is only whether
this crate **builds** the ~90MB kernel. Several separate projects on one
server should compile Rust only and share one `liblightpanda.so`.

| Choice | When | What `cargo build` does |
|---|---|---|
| **auto** (default) | Engine already on the machine | Link it. No Zig, no copy. |
| **auto** | No engine found | Same as bundled (first machine). |
| **system** | Every app crate on a server | Rust only. Error if no kernel. |
| **bundled** | This binary must carry the kernel | Build/download + copy `.so`. |

```toml
# app A / app B / app C — do not compile the browser
wisp = { path = "../browser/sdk/lightpanda", default-features = false, features = ["fp-win", "system"] }
```

Or keep default features and pin the machine once (all projects pick it up):

```toml
# ~/.cargo/config.toml  or  /etc/… or the app's .cargo/config.toml
[env]
LIGHTPANDA_ENGINE = "system"
LIGHTPANDA_LIB_DIR = "/usr/local/lib"
```

```bash
# this project only
LIGHTPANDA_ENGINE=system cargo build --release
LIGHTPANDA_ENGINE=bundled cargo build --release
```

`runtime().engine_mode` is `system` or `bundled` after the choice is resolved.

The in-process kernel caps each isolate at 256MB (`LIGHTPANDA_V8_MAX_HEAP_MB`)
and normally loads images, stylesheets, iframes and workers. Use `Resources::none()` to disable extra document resources. **Protocol mode** (`Session::protocol`,
`Browser::defaults().protocol()`) sets 64MB and `Resources::none()` unless you
already exported those env vars. Inside one business, high concurrency is
one `Hub::protocol` slot and many `req` calls. Across businesses, high
concurrency is one `Fleet` and one process per name. After a long `eval` /
warm, call `page.gc()`.

**Windows:** Lightpanda has no native Windows engine (no official `libc_v8`
for Windows). The crate will not download a `.dll`. Build and run on Linux,
macOS, or WSL.

## Build from this repo (developers)

```bash
# Linux / macOS / WSL — production engine (ReleaseFast + strip)
make download-v8   # once
zig build lib -Doptimize=ReleaseFast
cargo test --release --manifest-path sdk/lightpanda/Cargo.toml
```

`cargo build --release` from this crate also builds Zig as `ReleaseFast`
(override with `LIGHTPANDA_ZIG_OPTIMIZE=Debug` if you need engine asserts).

Force compiling with Zig instead of downloading a release zip:

```bash
export LIGHTPANDA_FORCE_SOURCE=1
```

## crates.io

Publish **only** this Rust crate. Ship the engine as GitHub Release zips
(the crate tarball cannot hold V8). Tag `sdk-v*` **before** `cargo publish`,
so `build.rs` has something to download.

Supported prebuilt targets from CI:

- `x86_64-linux`
- `aarch64-linux`
- `aarch64-macos`
- `x86_64-macos`
