# Wisp — Rust 无头浏览器自动化 SDK

**Wisp 将 [Servo](https://github.com/servo/servo) 嵌入 Rust 应用。** 你可以打开需要 JavaScript 的网页，操作表单，再把结果读成 Rust 结构体、可见文本或 Markdown。默认浏览器在应用进程内运行，无需 Chromium、独立浏览器服务或 CDP 连接。

[English](https://github.com/0xleft99/wisp/blob/main/README.md) · [安装包](https://crates.io/crates/wisp-browser) · [示例](https://github.com/0xleft99/wisp/blob/main/crates/wisp/examples/catalog/main.rs) · [架构](https://github.com/0xleft99/wisp/blob/main/docs/PROJECT.md) · [许可证](https://github.com/0xleft99/wisp/blob/main/LICENSE)

## 快速开始

```sh
cargo new catalog-reader
cd catalog-reader
cargo add wisp-browser
```

安装的包名是 **wisp-browser**，代码中导入的是 **wisp**。发布包自带已打补丁的 Servo 源码和独立锁文件。无需克隆仓库、修改工作区补丁或运行准备脚本。请准备稳定版 Rust 和 [Servo 原生构建依赖](https://book.servo.org/building/building.html)。首次构建需要下载未缓存的依赖，并为引擎编译预留时间和磁盘空间。即使应用使用调试模式，引擎也按 release 模式编译。

将下面的代码放进 `src/main.rs`。示例在初始空白页里创建商品卡片，点击按钮后，页面延迟更新购物车。程序等待可见结果，不靠固定休眠猜测时机。运行时无需启动服务、访问外站或登录账号。

```rust
use wisp::Browser;

fn main() -> wisp::Result<()> {
    let browser = Browser::new()?;
    let page = browser.new_page()?;
    page.evaluate::<()>(r#"
        void (document.body.innerHTML = `
            <h1>Rust Book</h1>
            <button onclick="setTimeout(() => {
                document.querySelector('p').textContent = '1 item';
            }, 50)">Add to cart</button>
            <p>Empty</p>
        `)
    "#)?;

    page.button("Add to cart").click()?;
    page.wait().timeout_secs(5).text("1 item")?;
    println!("{}: {}", page.text("h1")?, page.text("p")?);
    Ok(())
}
```

执行 `cargo run`，预期输出：

```text
Rust Book: 1 item
```

要测试真实 HTTP 请求，可把[自带本地服务的完整示例](https://github.com/0xleft99/wisp/blob/main/release/smoke.rs)复制到同一文件。它会自动选择可用端口，验证正常读取、404、结构化提取和 JavaScript 执行。

## 根据任务选择入口

| 任务 | 接口 | 返回内容 |
| --- | --- | --- |
| 单次读取正文 | `browser.read(url)` | 一个包含 URL、标题、文本、Markdown 和语义节点的 `Document` |
| 等待前端渲染完成 | `read_when` 或 `read_options` | 所有指定文字同时可见时的文档 |
| 填表并检查结果 | `open_page` → 定位元素 → `wait` | 可继续交互的页面 |
| 不重新导航，读取当前页面 | `page.capture()` | 选定的文档字段 |
| 批量提取列表 | `select_all::<T>()` | 结构化记录数组 |
| 给 AI 提供操作列表 | `page.snapshot()` | 带索引的可操作元素 |

## 读取动态网页并处理失败

每个进程复用一个长期存活的浏览器。下面的函数接收已有的浏览器或页面。请传入你控制的 HTTP 或 HTTPS 地址。一次读取会发起导航，获取 Markdown 时直接复用返回的文档，不必重新读取。

```rust
use wisp::Browser;

fn catalog_markdown(browser: &Browser, url: &str) -> wisp::Result<String> {
    let result = browser.read_options(url)
        .require("商品目录")
        .require("搜索")
        .timeout_secs(15)
        .send();

    match result {
        Ok(doc) => Ok(doc.markdown),
        Err(err) => {
            eprintln!("kind={:?} outcome={:?} status={:?}",
                      err.kind(), err.outcome(), err.status());
            Err(err)
        }
    }
}
```

使用默认超时时间时，可简写为 `browser.read_when(url, ["商品目录", "搜索"])?`。错误页加载完毕不代表读取成功。用 `err.is_timeout()` 判断是否超时；拒绝访问、验证页和限流是不同的结果，应停止操作并把错误返回给调用者。没有状态码不等于 HTTP 200。在已打开的页面上，`page.status()?` 读取主文档的实际响应，不会补发请求。

## 搜索商品并提取结构化数据

下例对应仓库里的[商品目录页面](https://github.com/0xleft99/wisp/blob/main/crates/wisp/examples/catalog/catalog.html)。先用 `let page = browser.open_page(url)?;` 打开页面，再调用 `search(&page)?`。输入关键词后等待搜索结果出现，再以每张商品卡片为根节点提取字段。SDK 已导出派生宏，不必另装依赖。

```rust
use wisp::{Extract, Page};

#[derive(Debug, Extract)]
#[wisp(selector = ".product")]
struct Product {
    #[wisp(selector = ":scope", attr = "data-sku")]
    sku: String,
    #[wisp(text = ".name")]
    name: String,
    #[wisp(text = ".price")]
    price_cents: u32,
    #[wisp(selector = "a", attr = "href")]
    href: Option<String>,
}

fn search(page: &Page) -> wisp::Result<Vec<Product>> {
    page.by_placeholder("关键词").fill("Rust")?;
    page.button("搜索").click()?;
    page.wait().timeout_secs(5).visible("#ready")?;
    page.select_all::<Product>()
}
```

示例返回两条记录。第二件商品没有链接，`href` 为 `None`。提取属性时会保留 `/book` 这样的相对路径。若需要绝对地址，使用 `page.find("a").first().href()?`。

| SKU | 商品 | 价格（分） | href |
| --- | --- | ---: | --- |
| R1 | Rust Book | 5900 | /book |
| R2 | Rust Notes | 1900 | — |

## 在页面会话里请求数据

在 `search(&page)?` 之后执行 `quote(&page)?`。示例页面在展示结果时设置会话 Cookie，未搜索就请求库存或报价会得到 401。通过已打开的页面发起请求，浏览器会执行同源与 Cookie 规则。`get_json` 会检查响应状态；自定义请求则在解码前显式检查。

```rust
use wisp::{Page, Value, json};

fn quote(page: &Page) -> wisp::Result<Value> {
    let stock: Value = page.http().get_json("/stock")?;
    println!("Available: {}", stock["available"]);

    page.http().post("/quote")
        .json(&json!({"sku": "R1", "quantity": 2}))
        .send()?
        .error_for_status()?
        .json()
}
```

## 批量读取并保留每一项错误

简单批读使用 `browser.read_many(urls)?`。页面之间相互独立时，可以显式设置并发上限。外层结果表示批次是否执行，内层结果按输入顺序保留每个页面的成功或失败。

```rust
use wisp::Browser;

fn titles(browser: &Browser, urls: &[&str]) -> wisp::Result<()> {
    let results = browser.batch(urls)
        .concurrency(3)
        .run(|page, url| Ok(page.read(url)?.title))?;

    for (index, result) in results.into_iter().enumerate() {
        match result {
            Ok(title) => println!("{index}: {title}"),
            Err(err) => eprintln!("{index}: {:?} {:?}", err.kind(), err.status()),
        }
    }
    Ok(())
}
```

## 异步调用

异步应用用 `Browser::spawn()?` 代替 `Browser::new()?`，只初始化一次。对实际操作使用 `.await`，创建构建器和定位器时不需要等待。下面的函数可放在已有的异步执行器中。

```rust
use wisp::AsyncBrowser;

async fn search_names(browser: &AsyncBrowser, url: &str) -> wisp::Result<Vec<String>> {
    let page = browser.open_page(url).await?;
    page.by_placeholder("关键词").fill("Rust").await?;
    page.button("搜索").click().await?;
    page.wait().visible("#ready").await?;
    page.find(".product .name").texts().await
}
```

## 给 AI 提供页面上下文

用语义快照列出当前可操作的控件。`compact()` 返回简短文本，`json()?` 包括 URL、标题、Markdown 和操作信息。执行动作时必须使用产生该索引的快照，不能套用另一页保存的编号。

```rust
use wisp::Page;

fn inspect_search(page: &Page) -> wisp::Result<()> {
    let snapshot = page.snapshot()?;
    println!("{}", snapshot.compact());
    if let Some((id, _)) = snapshot.document.actions()
        .find(|(_, node)| node.role == "button" && node.name == "搜索")
    {
        println!("Search enabled: {}", snapshot.element(id)?.enabled()?);
    }
    Ok(())
}
```

导航或目标元素变化后重新获取快照。如果只需要正文，用 `page.capture().text().markdown().send()?`。Wisp 使用软件渲染计算布局并做输入命中测试，不提供截图接口。语义检查不能证明界面的视觉效果正确。

## 会话、隔离和性能

- 同一浏览器的同源页面共享 Cookie 和本地存储，会话存储按页面区分。不要让不同用户共用同一浏览器。
- 需要独立存储时，用 `cargo install --locked wisp-browser --bin wisp-worker` 安装版本匹配的工作进程，再把可信可执行文件路径传给 `browser.new_context(worker_path)?`。独立进程不等于操作系统沙箱，加载不受信任的页面前请阅读[安全范围](https://github.com/0xleft99/wisp/blob/main/docs/SECURITY_SCOPE.md)。
- 同一页面的命令按顺序执行，不同页面可以重叠等待网络。增加并发也可能增加峰值内存。用完及时关闭页面，并测量关页后的常驻内存。

在[包含 117 张照片的工作区实测](https://github.com/0xleft99/wisp/blob/main/docs/IMAGE_BENCHMARK.md)中，三页并发的峰值 RSS 比优化前降低了 7.4%–16.8%，吞吐变化因页面而异。三张服饰页全部关闭两秒后，进程反而多占约 162 MiB。发布包多了一层进程内序列化，不能把这组数据当作发布版性能。

## 示例与项目资料

[商品目录示例](https://github.com/0xleft99/wisp/blob/main/crates/wisp/examples/catalog/main.rs)包含本地 HTTP 服务、同步与异步两种实现，以及报价流程。在源码仓库中运行它之前，先按[贡献指南](https://github.com/0xleft99/wisp/blob/main/CONTRIBUTING.md)准备构建环境。仅在业务项目中使用 SDK 无需执行这一步。

```sh
cargo run --locked --release -p wisp --example catalog -- win sync
cargo run --locked --release -p wisp --example catalog -- ios async
```

平台名仅选择本地回环测试档案，不代表启动对应平台的原生浏览器。更多内容见 [SDK 指南](https://github.com/0xleft99/wisp/blob/main/.agents/skills/wisp/SKILL.md)、[经过测试的用法](https://github.com/0xleft99/wisp/blob/main/crates/wisp/examples/catalog/recipes.rs)、[发布流程](https://github.com/0xleft99/wisp/blob/main/docs/RELEASING.md)和[已知限制](https://github.com/0xleft99/wisp/blob/main/docs/NEXT.md)。

Wisp 采用 [AGPL-3.0-only](https://github.com/0xleft99/wisp/blob/main/LICENSE)。Servo 及其他依赖保留[各自的许可和版权声明](https://github.com/0xleft99/wisp/blob/main/LICENSING.md)。
