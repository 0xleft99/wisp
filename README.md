# Wisp — headless browser automation in Rust

[中文](README_CN.md) · [Architecture](docs/PROJECT.md) · [Validation](docs/PROGRESS.md)

Wisp embeds Servo 0.9.0 in the application process. The Rust SDK drives real WebViews without a desktop window, browser daemon or CDP connection. Inspect documents through JavaScript, visible text, Markdown and structured nodes. The software rendering context supports layout and input hit testing; Wisp does not expose screenshots.

## Run locally

Use the [Servo build prerequisites](https://book.servo.org/building/building.html) for your platform. The first release build compiles native dependencies including SpiderMonkey. The active workspace does not build Zig or V8.

Use the [four verified kernel overlays](vendor/kernel/README.md) before Cargo on a new checkout. The preparer reads the local Cargo cache; add `--fetch` only if the pinned archives are missing.

```sh
python3 vendor/kernel/prepare.py
cargo test --release --locked --workspace
cargo run --release --locked -p wisp-servo-headless -- 100
```

Both commands use synthetic documents. For local development add a path dependency on `crates/wisp`.

### Main-document HTTP status

This workspace already enables the [Servo network observer](vendor/servo-net-traits/README.md). To embed Wisp in a separate Cargo workspace, add the dependency to the application manifest and the patch to the **workspace root**. Paths below assume a sibling Wisp checkout. Cargo does not propagate dependency-level patches.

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

## Browser automation and structured extraction

The [Wisp SDK skill](.agents/skills/wisp/SKILL.md) is the single guide for synchronous and asynchronous calls, typed extraction, document reads, form interaction and browser Fetch. Both modes share an owner and deadlines. Only matching native main responses verify HTTP status. A completed load alone does not establish success.

Pages share origin-scoped state. For independent stores build the local context worker with `cargo build --release --locked --offline -p wisp --bin wisp-worker`. Only supply a trusted worker path. The former SDK path is a compatibility re-export, not a second engine.

Read [security scope](docs/SECURITY_SCOPE.md) before loading untrusted content. The in-process runtime is not a sandbox.

## License and provenance

[AGPL-3.0-only](LICENSE). Servo and its dependencies retain their respective licenses. Historical Zig sources based on Lightpanda remain in the repository with their original notices, outside the supported Rust build.
