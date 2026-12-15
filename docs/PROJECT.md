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
