# Wisp headless browser architecture

The Zig browser owns the document lifecycle, DOM, scheduling, networking and Web API bindings. Rust provides the HTML parser, image/Canvas raster functions, optional document export and the in-process SDK. V8, the native network stack and SQLite remain external native dependencies. No GUI, driver daemon, Python or Node runtime is required.

## Profiles

| Build | Entry points | Rendering |
| --- | --- | --- |
| `-Dprofile=full` (default) | CLI, servers, bundled agent and shared library | Raster, document layout for export, PNG and PDF |
| `-Dprofile=core` | CLI fetch/version/help and shared library | DOM geometry, semantic output, Canvas raster and image decoding. No document export. |

The SDK defaults include `jsrpc`. Use `default-features = false, features = ["system"]` with the Core library for the minimal synchronous SDK. Build profiles and resource policies are independent. The library names are identical: install into separate prefixes and select a single prefix for each process. Do not ship both the standalone CLI and library when an application needs only one.

## Document policy

Normal navigation loads stylesheets, frames, workers and images. CORS is enabled. An explicit CLI list replaces defaults and repeated flags add resources. `none` resets the set; `full` includes media. For the embedded library, the optional `LIGHTPANDA_LOAD_RESOURCES` environment variable overrides the initial set; explicit SDK resource masks replace it. Media bodies are opt-in, separate from ordinary images. Protocol sessions keep their explicit empty mask.

DOM and scroll changes schedule intersection checks. Geometry uses CSS box data, basic block and flex flow and fixed-width grid tracks. Images marked lazy wait for viewport intersection. Raster data is decoded on demand. The 32 MiB document budget counts network chunks retained for images, CSS image caching and media, not total process RSS or decoded pixels.

Navigation waits use the engine runner, not an extra timer settling delay. Use `wait_title`, `wait_selector` or `wait_script` for application readiness. `last_nav()?.disposition()` distinguishes HTTP outcomes; content assertions are still mandatory.

## V2 implementation and limits

- Computed style: Zig resolves the supported inline and stylesheet declarations, including per-edge shorthand expansion, selected inherited values and bounded whole-value custom property references. Views are live. DOM geometry and Rust flow layout consume the same physical border widths. Rendered text filters hidden runs without dropping a descendant that explicitly restores visibility. Raw DOM text is unchanged. Ordinary non-positioned blocks can fill a definite parent content width. Horizontal translations affect visual rectangles, not layout offsets.
- Geometry: Zig extracts cascade winners; the Rust Taffy adapter computes flex/grid formatting contexts, including growth, shrinkage, line wrapping, alignment, fractional tracks and spans. Text measurement and Canvas share a bundled fallback face. Geometry is cached by document version and invalidated on style/viewport changes. Painting is not required for bounding boxes, hit testing or intersections. Each context is bounded to 8,192 nodes, depth 64, 65,536 words and 256 declared grid tracks. Complex browser CSS, auto-repeat and full text shaping are not implied.
- Fetch: request construction and cloning have separate header lists, dependent abort signals and single-consumption bodies. The byte-backed case creates a readable stream on demand. Pending script streams reuse the existing asynchronous consumer; HTTP uploads still need a fully buffered, closed source. Header iteration combines repeated fields in sorted order without changing the transport list. HEAD selects the native no-body transfer mode.
- Scrollports: explicit overflow containers use client and content dimensions to bound offsets. Normal-flow blocks start separate rows; adjacent inline boxes share a row. Pointing an agent at a descendant can scroll the closest container or walk outward. This is immediate physical-axis positioning, not a general CSS scroll engine.
- Streams: `ReadableStream.tee()` owns one upstream reader. Either branch can pull. Both cancellations cancel the source; terminal states propagate to both readers. `Response.clone()` forks live bodies and rejects used/locked bodies. Abort signals detach in-flight Fetch transfers. This is not a claim that every network transport streams incrementally.
- Service workers: a separate V8 worker context runs classic same-origin scripts in secure contexts, including loopback fixtures. Installation and activation use real extendable tasks. The registry retains scripts by scope across navigation within one session, and a new document restores its matching worker. Controlled same-origin GET Fetch calls can receive a worker response. Core does not install a system service, support push/background synchronization, or intercept every document navigation. It rejects unsupported module registrations and cross-origin or out-of-directory scopes.
- Cache Storage: named caches store response data, not handles into another realm. The in-memory session store is partitioned by origin and limited to 64 caches, 256 entries and 16 MiB. `put`, `add`, `match`, `keys` and `delete` are supported for ordinary GET content; partial, opaque, Vary-dependent and non-buffered pending bodies are not cached. Resetting the browser session clears registrations and caches.
- Rendering: HTML and offscreen 2D canvases reuse the path and font rasterizers. Both use pixel-backed fills, gradients, patterns, glyphs and clips; these are not full GPU or platform font engines. CSS media evaluation supports numeric ranges, fractional lengths, aspect ratios, resolution and viewport-dependent units.
- Results: `page_result` describes content or an observed failure of the main document. Use `open_result` for navigation and `page_result` after an application wait. A returned HTTP document is not proof of a successful task. The SDK retains `NavigationStatus` for callers that only need the HTTP outcome.
