<h1 align="center">Wisp</h1>

<p align="center">
  <strong>基于 <a href="https://github.com/lightpanda-io/browser">Lightpanda</a> 构建的进程内无头浏览器引擎与 Rust 自动化 SDK。</strong><br>
  将 Zig + V8 浏览器内核直接链接进你的进程 —— 无需 Chromium，无需子进程，无需 CDP 通信开销。
</p>

<p align="center">
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-AGPL--3.0-blue.svg" alt="License: AGPL-3.0"></a>
  <img src="https://img.shields.io/badge/zig-0.16.0-f7a41d.svg" alt="Zig 0.16.0">
  <img src="https://img.shields.io/badge/rust-2021-dea584.svg" alt="Rust 2021">
  <img src="https://img.shields.io/badge/platform-Linux%20%7C%20macOS%20%7C%20WSL2-lightgrey.svg" alt="Platforms: Linux, macOS, WSL2">
</p>

<p align="center">
  <a href="README.md">English</a> | <strong>中文</strong>
</p>

---

## 项目简介

**Wisp** 基于 [Lightpanda Browser](https://github.com/lightpanda-io/browser)（使用 Zig 从零编写的轻量级无头浏览器，集成 V8、BoringSSL、libcurl 与 html5ever）扩展而来，将其打造为**可嵌入、进程内运行的浏览器引擎**（`liblightpanda`），并提供完整的 **Rust SDK**（`sdk/lightpanda`）。

与传统启动重量级 Chromium 并通过 WebSocket/CDP 远程操控的方案不同，Wisp 通过 C ABI（`lightpanda.h`）直接将浏览器内核链接到你的 Rust 程序中。在保留 Lightpanda 低内存占用与原生执行速度的同时，提供了引擎层 TLS/HTTP2 与浏览器指纹、Protocol 协议模式、请求拦截、时间线追踪、`Hub`/`Fleet` 并发隔离，以及完整的独立 CLI（`fetch`、`serve`、`mcp`、`agent`）。

> 本仓库仅包含引擎核心、Rust SDK 与通用示例（`basic`、`async`、`session`、`hub`、`fleet`、`login`、`origin`、`trace` 等），不包含任何特定站点的私有测试项目或构建产物，拉取后即可直接编译使用。

## 核心特性

- **进程内引擎与 Rust SDK（`wisp`）**
  - 将 Zig 浏览器引擎编译为共享库（`liblightpanda`）并暴露 C ABI（`sdk/lightpanda/include/lightpanda.h`），零子进程启动与序列化开销。
  - 同时提供同步 API（`Browser`）与异步句柄（`AsyncBrowser`，通过 `Browser::spawn()` 创建，支持 Tokio `.await` 或无运行时 `.block()`）。
  - 支持 `auto` / `system` / `bundled` 三种内核链接模式，同一台服务器上的多个 Rust 服务可共享一份 `liblightpanda.so`，业务方无需安装 Zig。

- **Protocol 模式、`Hub` 与 `Fleet` 并发架构**
  - **Protocol 模式（`Session::protocol()`）**：直接复用引擎的 BoringSSL TLS 指纹、HTTP/2 参数、代理与 Cookie Jar 发起 HTTP 请求，无多余页面 JS 开销；遇到需要执行脚本或写 Cookie 的 HTML 响应时，可通过 `play()` / `play_until()` 原地执行并立即释放文档，仅保留 Cookie Jar。
  - **共享引擎（`Hub`）**：跨接口复用单个 V8 Isolate 与 Cookie Jar，支持多标签页（`Hub::get().session("app")?.tab("login")`）。
  - **多进程隔离（`Fleet` + `wisp-worker`）**：按业务维度为每个任务分配独立工作进程（`Fleet::business`），隔离进程级全局状态（指纹快照、时区、HTTP/2 配置），实现多指纹真并行。

- **引擎层 TLS、HTTP/2 与浏览器指纹**
  - **TLS & HTTP/2 拟真**：基于 BoringSSL + libcurl 实现 Chrome 风格 TLS ClientHello（`X25519MLKEM768` 混合密钥交换、Chrome 加密套件与签名算法、GREASE、ECH GREASE、ALPS `h2`、Brotli 证书压缩、`zstd` Accept-Encoding，以及 Chrome Akamai HTTP/2 `SETTINGS` / `WINDOW_UPDATE` / 伪头部顺序）。
  - **原生指纹叠加层**：直接在 Rust/Zig 引擎层生效（非页面 JS 注入），覆盖 `Navigator`、`NavigatorUAData`、`Sec-Ch-Ua*`、`Screen`、`Viewport`、`Timezone`/`Locale`、`Plugins`、`WebGL`、确定性种子 `Canvas` 2D 像素噪声、`AudioContext`/`OfflineAudioContext`、`RTCPeerConnection` 以及 Chrome 兼容 Web API。
  - **类型化 Rust 构建器 & CLI 支持**：按平台按需开启预设（`fp-win`、`fp-mac`、`fp-linux`、`fp-all`），并支持 CLI `--fingerprint <PATH>` 与 CDP `LP.setFingerprint` / `LP.clearFingerprint` / `LP.getFingerprint`。

- **网络拦截、时间线追踪与媒体提取**
  - **请求 Hook（`page.hook(...)`）**：支持通配符、JS 正则或精确 URL 匹配，对 XHR、Fetch、Document、Script、Image、Media 执行 `listen`、`modify`、`fulfill`、`pause`（`wait_pending` → `resume` / `reply` / `fail_request`）和 `abort`。
  - **时间线追踪（`page.trace()`）**：结构化 JSON 记录 HTTP 请求/响应、JS 环境属性读取（`env().was_read("navigator.userAgent")`）、脚本事件、失败记录和媒体资源，支持 URL glob 查询与 `dump_to_dir` 导出。
  - **WebSocket / SSE 与媒体提取**：监听页面内 `WebSocket` 和 `EventSource` 帧（`streams()`、`wait_ws`、`wait_sse`），直接导出 `<img>`、`<canvas>` PNG、`<audio>`/`<video>` 字节流，以及带会话 Cookie 的 `fetch_bytes` / `download`。

- **自动化操作、类型化调用、`JsRpc` 与可选视觉模块**
  - 支持多种定位器（`By`、CSS、`text=`、`@attr=`、`xpath:`、`role:`、Shadow DOM 穿透、iframe）、可信输入事件、滑块/指针拖拽（`slide`、`drag_by`、`drag_onto`）、丰富等待条件（`wait_visible`、`wait_clickable`、`wait_stable` 等）及持久化 `user_data` 会话目录。
  - 提供类型化页面函数调用器 `Call`、`wisp::js!()` 脚本嵌入（开启 `external-js` 可运行时热加载）、内置 HTTP/HTTPS/WS/WSS `JsRpc` 服务，以及可选的 `vision` 图像与缺口分析模块。

- **完整独立 CLI**
  - 保留并扩展 Lightpanda 原生命令行能力：`fetch`（导出 HTML、Markdown、PNG、语义树、JSON）、`serve`（CDP 与 WebDriver BiDi 服务）、`mcp`（支持 stdio 与多会话隔离的 HTTP MCP 服务）、`agent` 与 `run`。

## 架构概览

```text
┌───────────────────────────────────────────────────────────────────────┐
│                           你的 Rust 应用                               │
│   Browser / AsyncBrowser  │  Session (Protocol)  │  Hub  │  Fleet     │
└───────────────────────────┴──────────────────────┴───────┴────────────┘
                                     │
                     C ABI (sdk/lightpanda/include/lightpanda.h)
                                     │
┌────────────────────────────────────▼──────────────────────────────────┐
│                     liblightpanda (src/embed.zig)                     │
├────────────────────┬───────────────────────┬──────────────────────────┤
│     浏览器引擎       │        网络协议栈       │       Rust 原生库         │
│  • V8 JS 引擎       │  • libcurl + BoringSSL│  • html5ever (HTML 解析) │
│  • DOM / Web APIs  │  • TLS & H2 指纹配置    │  • fingerprint (指纹层)   │
│  • Canvas / WebGL  │  • 请求 Hook 拦截       │  • render (PNG / PDF)    │
│  • Audio / WebRTC  │  • Cookie Jar / 代理   │                          │
└────────────────────┴───────────────────────┴──────────────────────────┘
```

## 快速开始（Rust SDK）

### 轻量无头浏览器 Core

普通导航默认加载外部样式、iframe、Worker 和图片，音视频正文默认不下载。可用 `--load-resources none` 或 Rust 的 `Resources::none()` 关闭额外资源。Core 保留 DOM 布局、语义提取和基础 Canvas，不包含独立服务与整页 PNG/PDF 导出。

```sh
make download-v8
zig build install lib -Dprofile=core -Doptimize=ReleaseSmall --prefix zig-out/core
LIGHTPANDA_ENGINE=system LIGHTPANDA_LIB_DIR="$PWD/zig-out/core/lib" \
  cargo run --manifest-path sdk/lightpanda/Cargo.toml --no-default-features \
  --features system --example browser_environment -- --cli "$PWD/zig-out/core/bin/lightpanda"
```

示例只访问本地测试页，验证正文、按钮、样式、子页面、Worker 和 HTTP 状态分类。命令末尾加 `--stress` 可验证连续 100 次导航。详见[架构](docs/PROJECT.md)与[测试边界](docs/SECURITY_SCOPE.md)。

### 页面结果分类

`fetch --json --dump markdown` 会返回 `page_result`、`http_status`、`error` 和 `content`。Rust 同步和异步接口均支持 `open_result(url)`、`page_result()`。若希望 HTTP 4xx/5xx 返回非零退出码，额外加 `--fail-on-http-error`。

- `content`：有页面内容，仍需检查业务字段。动态页面可等待目标元素后再取结果。
- `empty`：当前没有可提取内容。
- `challenge`、`access_denied`、`rate_limited`：验证、拒绝、限流。应停止当前提取流程。
- `network_error`、`http_error`、`render_error`：传输、HTTP 或渲染失败。

在上面的本地示例命令末尾加 `--environment --stress`，可验证弹性布局、流克隆、Service Worker 跨导航恢复、Canvas 和连续 100 次导航。测试使用本地页面，不访问公开站点。

### 1. 添加依赖

```toml
[dependencies]
wisp = { git = "https://github.com/0xleft99/wisp" }
# 或引用本地路径：
# wisp = { path = "sdk/lightpanda" }
```

默认开启 `fp-win`、`auto`、`tokio`、`vision`、`jsrpc` 特性；如需启用 macOS / Linux 指纹预设：

```toml
wisp = { git = "https://github.com/0xleft99/wisp", features = ["fp-all"] }
```

### 2. 基础进程内自动化

```rust
use wisp::{json, Browser};

fn main() -> Result<(), wisp::Error> {
    // 默认配置：chrome-win + zh-CN + 10s 超时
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

### 3. 异步句柄与请求拦截

`Browser` 具有 V8 线程亲和性，需留在创建线程使用；调用 `Browser::spawn()` 可获取 `Send` 的 `AsyncBrowser`（既支持 Tokio `.await`，也支持无运行时的 `.block()`）：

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

### 4. 引擎级指纹配置

```rust
use wisp::{Browser, Canvas, Fingerprint, Viewport, Webgl};

let mut page = Browser::launch()?;
page.set_fingerprint(
    Fingerprint::chrome_win()
        .zh_cn()
        .viewport(Viewport::fhd())
        .hardware_concurrency(16)
        .webgl(Webgl::nvidia_rtx_4070())
        .canvas(Canvas::new(42, 2)),
)?;
```

内置区域快捷方法：`.zh_cn()`、`.zh_tw()`、`.en_us()`、`.en_gb()`、`.ja_jp()`、`.ko_kr()`，也可通过 `Fingerprint::json(...)` 传入原始 JSON。

### 5. Protocol 模式与 `Fleet` 多进程隔离

当热路径以 HTTP 请求为主、只需在必要时执行页面 HTML 时，使用 `Session::protocol()`：

```rust
use wisp::{json, PlayUntil, Session};

let mut s = Session::protocol()?;
let home = s.get("https://example.com/")?;
if home.status != 200 {
    // 禁用图片/样式/iframe/worker，仅执行该响应 HTML 等待指定 Cookie 写入后即释放文档
    s.play_until(&home, PlayUntil::cookie("sid"))?;
}

let token = s
    .req("POST", "https://api.example.com/auth")
    .json(&json!({ "id": "1" }))
    .send()?
    .json()?;
```

需要在同一应用中并发运行多个不同指纹/时区/业务的实例时，使用 `Fleet`（每业务一个独立 OS 进程）：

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

### 6. 时间线追踪与 `JsRpc`

```rust
// 时间线追踪：记录 HTTP 流量与 JS 环境属性读取
let mut page = Browser::builder().fingerprint(Fingerprint::chrome_win()).launch()?;
page.trace().enable()?;
page.open("https://example.com/login")?;
let token = page.trace().request("**/login")?.json("data.token")?;
assert!(page.trace().env().was_read("navigator.userAgent"));

// 内置 JsRpc（支持 HTTP / HTTPS / WS / WSS）
page.serve_jsrpc("127.0.0.1:12080")?;
page.jsrpc_action("demo", "add", "function (param) { return param + 1; }")?;
page.pump(0)?;
```

更多 Rust API 详解（定位器、`Call`、`wisp::js!`、`Hub`、下载管理、`vision`、编译模式）请参阅 [sdk/lightpanda/README.md](sdk/lightpanda/README.md)。仓库中自带可直接运行的通用示例位于 `sdk/lightpanda/examples/`（`basic`、`async`、`async_eval`、`session`、`hub`、`fleet`、`login`、`origin`、`trace`）。

## 内核链接模式

同一台机器上的多个 Rust 项目可共享一份预编译的 `liblightpanda`，无需重复编译 Zig：

| 模式 | 行为说明 |
| :--- | :--- |
| `auto` *（默认）* | 若本机已有 `liblightpanda` 则直接链接；否则自动下载或编译。 |
| `system` | 纯 Rust 编译，仅链接系统已有内核；未找到时报错。 |
| `bundled` | 始终编译或下载 `liblightpanda` 并复制到产物旁。 |

可通过 Cargo Feature 或环境变量切换：

```bash
export LIGHTPANDA_ENGINE=system
export LIGHTPANDA_LIB_DIR=/usr/local/lib
```

发布 `sdk-v*` Tag 后，GitHub Actions（`.github/workflows/sdk-lib.yml`）会自动构建各平台 `lightpanda-{arch}-{os}.zip` 并附在 Release 中，下游项目通过 `build.rs` 自动下载链接，**使用方无需安装 Zig**。可通过 `LIGHTPANDA_DOWNLOAD_BASE`、`LIGHTPANDA_SDK_TAG` 或 `LIGHTPANDA_FORCE_SOURCE=1` 覆盖。

## 独立 CLI 用法

```bash
# 抓取页面并导出为 HTML、Markdown、PNG 或语义树
./zig-out/bin/lightpanda fetch --dump markdown https://example.com

# 加载引擎级指纹 JSON 配置文件进行抓取
./zig-out/bin/lightpanda fetch --fingerprint profile.json --dump html https://example.com

# 启动 CDP / WebDriver BiDi 服务
./zig-out/bin/lightpanda serve --host 127.0.0.1 --port 9222

# 启动 MCP 服务（默认 stdio；指定 --port 启用按客户端隔离会话的 HTTP 模式）
./zig-out/bin/lightpanda mcp --port 9223

# 运行内置 AI 浏览代理或回放已保存的脚本
./zig-out/bin/lightpanda agent --task "extract top headlines from news.ycombinator.com"
./zig-out/bin/lightpanda run session.js
```

## 从源码构建

### 环境要求

- **Zig** `0.16.0`（见 [build.zig.zon](build.zig.zon) 中的 `minimum_zig_version`）
- **Rust** 工具链（`cargo`、`rustc`）
- **Linux（Debian/Ubuntu）**：
  ```bash
  sudo apt install xz-utils ca-certificates pkg-config libglib2.0-dev clang make curl git
  ```
- **macOS**：
  ```bash
  brew install cmake
  ```
- **Nix**：
  ```bash
  nix develop
  ```

### 下载预编译 V8 并构建

首次构建前请先执行 `make download-v8`（将预编译 V8 下载至 `.lp-cache/`，避免 10 分钟以上的 V8 源码编译）：

```bash
make download-v8

# 构建供 Rust SDK 链接的共享库（ReleaseFast）
zig build lib -Doptimize=ReleaseFast

# 构建独立 CLI 可执行文件（嵌入 V8 Snapshot）
make build          # ReleaseFast
make build-dev      # Debug
```

### 运行测试

```bash
# Zig 引擎单元测试（Debug 模式下内存泄漏会直接导致测试失败）
make test
make test F="server"
TEST_FILTER="WebApi: #selector_all" make test

# 检查 Zig 代码格式
zig fmt --check ./*.zig ./**/*.zig

# Rust SDK 测试与通用示例
cargo test --release --manifest-path sdk/lightpanda/Cargo.toml
cargo run --release --manifest-path sdk/lightpanda/Cargo.toml --example basic
```

## 仓库目录结构

| 路径 | 说明 |
| :--- | :--- |
| `src/` | Zig 无头浏览器核心引擎、CLI、CDP/BiDi 服务、MCP 服务与 Agent |
| `src/embed.zig` | 面向 Rust SDK 导出的进程内 C ABI（`liblightpanda`） |
| `src/browser/fingerprint.zig` | 引擎层指纹叠加的 Zig 视图 |
| `src/network/TlsFingerprint.zig` | Chrome 风格 BoringSSL TLS ClientHello 与 HTTP/2 配置 |
| `src/network/net_hook.zig` | 请求拦截引擎（`listen`、`modify`、`fulfill`、`pause`、`abort`） |
| `src/rust/` | 原生 Rust 静态库（`html5ever`、`fingerprint`、`render`、`ffi`） |
| `sdk/lightpanda/` | `wisp` Rust SDK、`wisp-worker`、C 头文件（`include/lightpanda.h`）、通用示例与测试 |
| `orderfile/` | 链接器代码布局优化工具 |

## 平台支持与注意事项

- **支持平台**：Linux（`x86_64`、`aarch64`）、macOS（`aarch64`、`x86_64`），以及 Windows **WSL2**。
- **Windows 原生**：暂不支持（上游无官方原生 Windows `libc_v8` 预编译库），请在 WSL2 中构建和运行。
- **Linux 动态链接**：依赖 `glibc`（容器请使用 `debian:bookworm-slim`、`ubuntu:24.04` 等 glibc 基础镜像，而非 Alpine/musl）。
- **线程与进程模型**：V8 Isolate 具有线程亲和性，同步 `Browser` 需留在创建线程，跨线程请用 `Browser::spawn()` / `Hub`；由于指纹快照、时区和 HTTP/2 参数在引擎内为进程级全局状态，多指纹并发请使用 `Fleet`。
- **非 Chrome 封装**：Wisp 是独立的进程内浏览器引擎，不附加运行中的 Chrome、不读取 Chrome 用户数据目录，也不加载 Chrome 扩展。

## 致谢与开源协议

Wisp 基于 Selecy SAS 开源的 [Lightpanda Browser](https://github.com/lightpanda-io/browser) 构建，并依赖 [V8](https://v8.dev/)、[BoringSSL](https://boringssl.googlesource.com/boringssl/)、[libcurl](https://curl.se/libcurl/) 与 [html5ever](https://github.com/servo/html5ever)。

本项目采用 **GNU Affero General Public License v3.0** 协议开源（详见 [LICENSE](LICENSE) / [LICENSING.md](LICENSING.md)）。
