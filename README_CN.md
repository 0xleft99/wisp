# Wisp — Rust 无头浏览器自动化 SDK

[English](README.md) · [架构](docs/PROJECT.md) · [验证记录](docs/PROGRESS.md) · [商品图实测](docs/IMAGE_BENCHMARK.md)

Wisp 在进程内嵌入 Servo 0.9.0，不启动桌面窗口或外部浏览器服务。软件渲染上下文用于布局和输入命中测试。读取页面以 DOM、可见文本、Markdown 和语义节点为准，不提供截图接口。

## 本地运行

先准备 [Servo 构建依赖](https://book.servo.org/building/building.html)。首次构建需要编译原生依赖，当前工作区不构建 Zig 或 V8。

首次构建先准备[四份内核补丁](vendor/kernel/README.md)。默认只读本地 Cargo 缓存，缺少固定版本归档时才加 `--fetch`。

```sh
python3 vendor/kernel/prepare.py
cargo test --release --locked --workspace
cargo run --release --locked -p wisp-servo-headless -- 100
cargo run --release --locked -p wisp --example catalog -- win sync
```

[商品目录示例](crates/wisp/examples/catalog/main.rs) 会启动本地回环服务，搜索商品、提取结构化数据并请求报价。将 `sync` 换成 `async` 可运行同一流程的异步版本。无需账号或外部商城。

## 图片密集型页面

符合条件的不透明图片按原始分辨率存储为 RGB，渲染时再展开。[117 张真实照片的本地回放](docs/IMAGE_BENCHMARK.md)显示，三页并发时峰值 RSS 降低了 7.4%–16.8%，吞吐变化因页面而异。三张服饰页全部关闭两秒后，进程反而多占约 162 MiB。设置并发上限时，应同时测量峰值和关页后的常驻内存。

## 接入 SDK

### 主文档 HTTP 状态

本仓库已启用 [Servo 网络观察模块](vendor/servo-net-traits/README.md)。其他 Cargo 工作区使用路径依赖时，请将依赖写入应用清单，将补丁写入**工作区根清单**。下面假设 Wisp 位于相邻目录。Cargo 不会继承依赖内部的补丁。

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

## 浏览器自动化和结构化提取

[Wisp SDK 业务规范](.agents/skills/wisp/SKILL.md) 是同步和异步调用、结构化提取、正文读取、表单交互及页面 Fetch 的唯一用法指南。两个模式共享运行时与超时机制。只有匹配的原生主响应才能确认 HTTP 状态，加载完成不代表请求成功。

多页面共享同源状态。独立存储上下文需用 `cargo build --release --locked --offline -p wisp --bin wisp-worker` 构建本地进程，只传入可信路径。旧 SDK 路径仅转接现有 API。

进程内运行不等于安全沙箱。加载非受信内容前阅读[安全范围](docs/SECURITY_SCOPE.md)。

项目采用 [AGPL-3.0-only](LICENSE)。历史 Lightpanda 派生代码保留原有版权声明。Servo 及依赖保留各自许可。
