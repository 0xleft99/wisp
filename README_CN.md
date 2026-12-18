# Wisp

**基于 [Servo](https://github.com/servo/servo) 的进程内无头浏览器与 Rust 自动化 SDK。**

Wisp 把浏览器直接嵌入 Rust 应用。你可以打开动态网页，等待页面内容出现，填写表单，再把结果读成 Markdown 或 Rust 结构体。默认模式无需安装 Chromium、启动独立浏览器进程或通过 CDP 发送指令。

[English](README.md) · **中文** · [源码](crates/wisp) · [SDK 使用指南](.agents/skills/wisp/SKILL.md) · [架构](docs/PROJECT.md) · [AGPL-3.0-only](LICENSE)

> **当前版本**：`main` 使用 Servo 0.9.0。SDK 入口是 [crates/wisp](crates/wisp)，依赖与测试由 Cargo 管理。

## 用 Wisp 读取动态网页

以商品搜索为例：输入关键词，点击搜索，等价格出现，再从每张商品卡片中提取名称、价格和链接。Servo 负责执行 JavaScript、构建 DOM 和计算布局；Wisp 将这些操作封装为同步和异步 Rust API。

| 任务 | SDK 用法 |
| --- | --- |
| 读取正文 | `read` 返回标题、可见文本、Markdown 和语义节点；`read_when` 等待指定文本全部出现 |
| 操作页面 | 用 `by_placeholder`、`button` 或 CSS 定位元素，用 `fill`、`click` 操作，用 `wait` 等待结果 |
| 提取结构化数据 | 用 `#[derive(Extract)]` 定义字段，调用 `select_all` 批量读取 |
| 给 AI 提供页面上下文 | 用 `snapshot` 获取语义快照和可操作元素；页面变化后重新获取快照 |
| 批量读取 | 用 `read_many` 读取多个页面，按输入顺序处理每项结果 |

## 快速开始

准备稳定版 Rust（2024 edition）、`patch` 和 [Servo 原生构建依赖](https://book.servo.org/building/building.html)。首次构建包含 SpiderMonkey。

```sh
git clone https://github.com/0xleft99/wisp.git
cd wisp
cargo run --locked --manifest-path tools/Cargo.toml -- prepare --fetch
cargo run --release --locked -p wisp --example catalog -- win sync
```

[商品目录示例](crates/wisp/examples/catalog/main.rs) 自带本地 HTTP 服务，无需账号。运行成功后会输出两件商品、库存和报价。将 `sync` 换成 `async` 即可运行异步版本。

[Rust 准备工具](tools/src/main.rs) 校验四个固定版本的依赖包，应用[内核补丁](vendor/kernel/README.md)。`--fetch` 只用于补齐本地缺失的归档；缓存齐全时可省略。运行工作区测试和 100 次本地导航检查：

```sh
cargo test --release --locked --workspace
cargo run --release --locked -p wisp-servo-headless -- 100
```

## 在 Rust 项目中接入

下面假设应用与 Wisp 源码目录相邻，且已运行上面的准备命令。将 `wisp` 依赖写入应用的 `Cargo.toml`，将五条补丁写入**工作区根清单**。Cargo 不会继承依赖内部的补丁。

```toml
[dependencies]
wisp = { path = "../wisp/crates/wisp" }

[patch.crates-io]
servo-net-traits = { path = "../wisp/vendor/servo-net-traits" }
servo-pixels = { path = "../wisp/.wisp/kernel-0.9.0/servo-pixels" }
servo-paint-api = { path = "../wisp/.wisp/kernel-0.9.0/servo-paint-api" }
servo-net = { path = "../wisp/.wisp/kernel-0.9.0/servo-net" }
servo-paint = { path = "../wisp/.wisp/kernel-0.9.0/servo-paint" }
```

## 运行与隔离

- 每个进程复用一个 `Browser`。同步入口是 `Browser::new()`，异步入口是 `Browser::spawn()`。同一页的操作按顺序执行，不同页可以同时等待网络响应。
- 同一浏览器内的页面共享同源状态。需要独立存储时，可用 `cargo build --release --locked -p wisp --bin wisp-worker` 构建可选工作进程。进程隔离不等于安全沙箱，详见[安全范围](docs/SECURITY_SCOPE.md)。
- [主文档响应观察器](vendor/servo-net-traits/README.md) 根据实际响应判断 HTTP 状态。页面加载完成不等于请求成功。软件渲染用于布局和输入命中测试，SDK 不提供截图接口。

## 性能与验证

[117 张真实商品照片的本地回放](docs/IMAGE_BENCHMARK.md)中，三页并发的峰值 RSS 降低了 7.4%–16.8%，吞吐变化因页面而异。三张服饰页全部关闭两秒后，进程反而多占约 162 MiB。选择并发上限时，应同时测量峰值和关页后的常驻内存。

[验证记录](docs/PROGRESS.md) · [测试方法](labs/servo-headless/README.md) · [待解决问题](docs/NEXT.md)

## 许可与历史

Wisp 采用 [AGPL-3.0-only](LICENSE)。Servo 及其依赖保留各自的许可。旧内核已从当前源码树移除，历史来源与版权声明见[许可说明](LICENSING.md)。
