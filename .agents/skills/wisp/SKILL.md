---
name: wisp
description: 编写或审查 Wisp Rust 浏览器自动化、网页读取、表单、结构化提取、页面 Fetch 与 AI 快照业务时使用。规定同步和异步共用的一套写法，适用于本仓库和下游应用。
---

# Wisp 业务规范

应用项目用 `cargo add wisp-browser` 安装，代码用 `use wisp::Browser;`。本仓库源码入口为 crates/wisp。新业务按任务选下列唯一写法；旧接口只用于维护已有调用和回归测试。不要把历史 SDK、实验脚本或底层命令当作示例。新增业务能力先更新本文件，再更新实现与测试。先完成全部改动，最后统一验证。

## 生命周期与结果

- 每进程一个长生命周期 Browser：同步 Browser::new()?，异步 Browser::spawn()?。自定义视口与超时用 Browser::builder().viewport(1280, 800).timeout_secs(15)，同步以 launch()? 结束，异步以 spawn()? 结束。
- Browser 有默认页。单次正文用 browser.read(url)?；等待多个可见片段同时出现用 read_when(url, ["标题", "价格"])?；仅需自定义单次期限才用 read_options(url).require("标题").timeout_secs(15).send()?。直接消费返回的 Document，不重复取快照。失败处理 err.outcome()、err.status()、err.kind()，不要把加载完成当成 HTTP 成功。
- 需要交互用 browser.open_page(url)?，复用同一页用 page.open(url)?。离开作用域释放；不要跨用户共享同源页面。严格隔离用 browser.new_context(worker_path)?，每个上下文启动独立的本地 wisp-worker 进程，不是 OS 安全沙箱。
- 异步只在产生结果的操作上加 .await，构建器、定位器和本地数据转换不加。禁止在异步业务中调用 block。多页批读用 read_many；自定义任务用 batch(urls).run，结果按输入顺序检查每项错误。限制并发，不把单引擎当作多核并行。

## 交互与数据

以下两个函数是同一业务的两种执行模式；保持方法名、选择器和数据模型一致。

```rust
use wisp::{Browser, AsyncBrowser, Extract, Result};

#[derive(Debug, Extract)]
#[wisp(selector = ".product")]
struct Product {
    #[wisp(text = ".name")]
    name: String,
    #[wisp(selector = "a", attr = "href")]
    href: Option<String>,
}

fn search(browser: &Browser, url: &str, keyword: &str) -> Result<Vec<Product>> {
    let page = browser.open_page(url)?;
    page.by_placeholder("关键词").fill(keyword)?;
    page.button("搜索").click()?;
    page.wait().visible(".product")?;
    page.select_all::<Product>()
}

async fn search_async(browser: &AsyncBrowser, url: &str, keyword: &str) -> Result<Vec<Product>> {
    let page = browser.open_page(url).await?;
    page.by_placeholder("关键词").fill(keyword).await?;
    page.button("搜索").click().await?;
    page.wait().visible(".product").await?;
    page.select_all::<Product>().await
}
```

- CSS 用 find，文字用 by_text，具名按钮/链接用 button/link，输入用 by_placeholder 或 email/password/phone。局部查找沿用相同方法；同源子文档用 frame，开放影子树用 shadow。集合用 first/last/nth/count/texts/attrs；nth 从 0 开始。单字段直接 page.text 或 page.attr，绝对地址用 href/src。批量填写用 fill_form。
- 等待统一 page.wait()，按需 timeout_secs；selector 只判断存在，visible 判断可见，gone 判断移除，hidden 允许不存在；还有 enabled、text、count、min_count、title、url、script。条件不得有副作用，禁止固定睡眠代替业务完成条件。
- 固定数据模型使用上面的 Extract，单条 select，多条 select_all；可缺失字段用 Option。只有运行时决定字段才用 page.extract(".row").text("name", "h2").attr("id", "a", "data-id").json()?。不要按行跨线程循环读字段。
- 浏览器请求统一 page.http().post("/search").json(&payload).send()?.error_for_status()?.json::<T>()?；读取 JSON 的 GET 用 page.http().get_json::<T>(path)?。遵守同源与跨域规则。主文档状态用 page.status()，不得补发请求推断。
- 页面存储用 cookies()、local_storage()、session_storage()。不记录凭据、Cookie 或敏感正文。脚本仅用于 SDK 不覆盖的条件：静态表达式 evaluate，动态参数 call("arg => arg", value)，不要拼接输入。
- 对当前页面组合读取用 capture().text().markdown().send()?；AI 操作用 snapshot()?.compact()，按该快照的 element(index) 操作；页面或目标变化时重新取快照，禁止盲目重放点击。
- 遇到拒绝、验证、限流停止并返回分类。测试仅用回环或合成文档。只有维护仓库源码时才执行 cargo run --locked --manifest-path tools/Cargo.toml -- prepare --fetch，发布包不要求下游配置补丁。

## 回环兼容性档案

仅对自有 HTTP IPv4 回环夹具启用档案。业务代码直接传 `Fingerprint::windows()`、`mac()`、`linux()`、`safari()`、`ios()` 或 `android()`。不手写档案加载函数，不复制 JSON，不需要额外的 build()。普通浏览不传档案。同步与异步二选一，每个进程只启动一次。

```rust
use wisp::{AsyncBrowser, Browser, BrowserBuilder, Fingerprint, Result};

fn configured() -> BrowserBuilder {
    Browser::builder()
        .fingerprint(Fingerprint::ios()
            .region("zh-CN", "Asia/Shanghai")
            .viewport_width(393))
        .timeout_secs(15)
}

fn sync_browser() -> Result<Browser> { configured().launch() }
fn async_browser() -> Result<AsyncBrowser> { configured().spawn() }
```

- 用 `Fingerprint::new()` 从空档案开始。所有设置按调用顺序生效，后写覆盖；单字段只修改目标值，嵌套配置保留同级字段。复用基础档案先 clone()。视口优先使用档案中的维度；超时属于浏览器。
- `region("zh-CN", "Asia/Shanghai")` 同步写入 language、languages、acceptLanguage、locale、timezone。只改时区用 timezone；单改 language 不联动 languages，启动时检查首选语言与列表首项是否一致。切换地区优先用 region。
- 屏幕与窗口：screen、available_screen、viewport、viewport_width、viewport_height、outer_size、screen_position、dpr。设备：hardware_concurrency、device_memory、max_touch_points。其他字段见 [Fingerprint](../../../crates/wisp-core/src/fingerprint.rs)。
- 仅配置交换使用 from_json、from_file、to_json 或 `fp.apply(wisp::json!({"viewport":{"width":393}}))?`。JSON 字段为 camelCase，嵌套对象递归合并，数组整体替换，null 清空可选字段，未知字段报错。旧结构体及 Serde 格式继续有效；反序列化 preset 字段不是加载预设。

未配置时不改变引擎。每份档案独占一个测试进程，所有页面继承；不按网址切换，不与其他用户共享。不对外站运行，不把档案用作访问授权、验证码处理或匿名保证。字段与限制见 docs/PROJECT.md 的回环档案表。统一离线验收：cargo fmt --all -- --check、cargo clippy --workspace --all-targets --release --locked --offline --no-deps -- -D warnings、cargo test --workspace --release --locked --offline。

可选图形/音频夹具沿用同一份 profile，使用 webgl 和 canvas.seed；只有实际可用的原生接口才会处理。检查 window.__wispFixture.unsupported，不能把缺失的 WebGL 或音频上下文当成通过。

### 可运行的商品查询示例

统一入口是 [catalog](../../../crates/wisp/examples/catalog/main.rs)。在仓库根目录执行：

```sh
cargo run --locked --offline --release -p wisp --example catalog -- win sync
cargo run --locked --offline --release -p wisp --example catalog -- ios async
cargo test --locked --offline --release -p wisp --example catalog -- --nocapture
```

- 第一个参数：`win`、`mac`、`linux`、`safari`（桌面）、`ios`（移动 Safari）、`android`；第二个参数为 `sync` 或 `async`。CLI 参数通过 `name.parse::<Fingerprint>()?` 选择内置档案；业务已知平台时直接使用对应构造函数。档案是合成兼容性输入，不是真实设备或浏览器内核。每次启动只选一份，示例不接收外部 URL。
- 页面打开后先核对主文档，再用 Locator + Wait 触发搜索。通过 Extract + Derive 提取结构体，金额使用整数分，缺失的链接用 Option。用当前 Page 的 Http + Session 查询库存和报价，服务端校验由页面交互建立的测试会话。无须手拼 JavaScript 或复制 Cookie。
- 档案测试取首段页面脚本、主请求和同页 Fetch 的观测值。Safari 两组不应发送 Chromium 客户端提示。只验证 Servo 中的输入与读回，不代表在目标系统或浏览器上实测。
- [扩展业务示例](../../../crates/wisp/examples/catalog/recipes.rs) 在同步矩阵中复用同一已搜索页面，展示局部定位、可选属性、动态字段、按需文档、快照、会话共享边界与批量读取；仅测试夹具核对首段脚本，业务操作不执行自定义脚本。页面会话 GET 用 session().get() 取完整响应，需要直接解码才用 http().get_json()。

## 性能与并发
- 复用一个 Browser 和原生同源缓存；相互独立的操作分配不同 Page。同页按提交顺序执行，跨页重叠等待，不要共享可变表单状态。批量任务显式指定有界 concurrency，逐项处理错误。不要通过忽略资源、缩短等待或丢失内容来提速。
- 只需动作列表用 actions()，要用原始父索引时仍用 document().actions()。等待优先使用 wait() 的具体条件。通用脚本条件必须无副作用。
- 仅本地测量设置 WISP_PERF_TRACE=1，读取标准错误中的聚合计数与耗时；正式对照关闭追踪。使用 Rust lab perf 的相同回环夹具交替测试，分别报告冷启动与复用场景，不把回环结果代替公网数据。

### 多核批读

独立且允许分开存储的任务可用 `let pool = browser.worker_pool(worker_path, 2)?;`，
再用 `pool.read_many(urls)?` 按输入顺序逐项检查结果。异步版两步都加 `.await`。
传本机构建的可信 wisp-worker 路径。池大小为 1–16，先从 2 开始，按 CPU、
整棵进程树 RSS 和吞吐调整。每个进程每次处理一个任务，复用引擎但每项都用新页；
进程内可能共享同源状态，进程间不共享。不要混用用户、依赖任务分配顺序或用它
替换依赖同一会话的批读。遇到拒绝或验证返回错误；不重放任务，不转移会话。
