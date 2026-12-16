# Wisp — Rust 无头浏览器自动化 SDK

[English](README.md) · [架构](docs/PROJECT.md) · [验证记录](docs/PROGRESS.md)

Wisp 在进程内嵌入 Servo 0.9.0，不启动桌面窗口或外部浏览器服务。软件渲染上下文用于布局和输入命中测试。读取页面以 DOM、可见文本、Markdown 和语义节点为准，不提供截图接口。

## 本地运行

先准备 [Servo 构建依赖](https://book.servo.org/building/building.html)。首次构建需要编译原生依赖，当前工作区不构建 Zig 或 V8。

```sh
cargo test --release --locked --workspace
cargo run --release --locked -p wisp-servo-headless -- 100
```

以上命令使用合成文档和本地回环服务。业务项目将路径依赖指向 `crates/wisp`。

### 主文档 HTTP 状态

本仓库已启用 [Servo 网络观察模块](vendor/servo-net-traits/README.md)。其他 Cargo 工作区使用路径依赖时，请将依赖写入应用清单，将补丁写入**工作区根清单**。下面假设 Wisp 位于相邻目录。Cargo 不会继承依赖内部的补丁。

```toml
[dependencies]
wisp = { path = "../wisp/crates/wisp" }

[patch.crates-io]
servo-net-traits = { path = "../wisp/vendor/servo-net-traits" }
```

`open_result()` 在同一条队列命令里完成导航和分类。`last_nav()?.status` 返回实际响应码，不把加载完成当成 200。未启用补丁或无法匹配主响应时，HTTP(S) 状态为 `None`，页面分类为 `Unverified`。读取这些值不会补发请求。

```rust
use wisp::Browser;

fn read(browser: &Browser, url: &str, required: &[&str]) -> wisp::Result<Option<String>> {
    let read = browser.open_document(url, required)?;
    Ok(read.document.map(|doc| doc.markdown))
}
```

读取软件包详情页时，把包名、安装命令和 README 标题传入 `required`。Wisp 等待这些文本在**同一份可见正文**中出现，比较时忽略 ASCII 大小写并合并连续空白。传入 `&[]` 表示加载后立即读取。通过 `read.nav` 和 `read.outcome` 查看结果：遇到拒绝或验证页面时不返回正文，等待文本超时则返回超时错误。整个过程不会重新发起导航。

- 异步入口为 `Browser::spawn()?`。任务可使用 `.await` 或 `.block()`。
- 每个进程仅初始化一次浏览器。已有实例时再次启动返回 Busy，最后一个句柄释放后重新启动返回 Closed。请复用浏览器，使用 `new_page()` 创建多个页面。同源页面共享 Cookie 和本地存储，不能用作独立用户的隔离边界。
- `evaluate::<T>()` 接受 JavaScript 表达式，等待 Promise 并反序列化 JSON。多条语句请放入立即执行函数。
- `document()` 读取主文档，生成可见文本、Markdown、角色与坐标。语义结果不是完整的系统无障碍树。
- `page_result()` 结合主响应与当前 DOM 判断结果。页面异步填充时，先等待目标元素再复查空文档。`session().get()` 在页面中发起新的 Fetch，遵循浏览器同源与跨域规则。
- [旧路径](sdk/lightpanda/README.md) 仅转接当前 API，不再构建旧内核。历史协议模式、旧 C ABI、网络改写、追踪和旧 CLI 不属于新工作区。

进程内运行不等于安全沙箱。加载非受信内容前阅读[安全范围](docs/SECURITY_SCOPE.md)。

项目采用 [AGPL-3.0-only](LICENSE)。历史 Lightpanda 派生代码保留原有版权声明。Servo 及依赖保留各自许可。
