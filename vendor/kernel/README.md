# Servo raster and WebRender overlays

Only four local diffs are maintained. Neither the Servo repository nor a
WebRender fork is required. The Rust implementation lives in
[crates/wisp-raster](../../crates/wisp-raster) and
[crates/wisp-plane](../../crates/wisp-plane). The patches apply to
[servo-net](https://crates.io/crates/servo-net/0.9.0),
[servo-pixels](https://crates.io/crates/servo-pixels/0.9.0),
[servo-paint-api](https://crates.io/crates/servo-paint-api/0.9.0) and
[servo-paint](https://crates.io/crates/servo-paint/0.9.0) at Servo
`d3c09dcb1e33f1106af961a2bb2e9db953b1edf8`. These upstream files and
modifications to them remain subject to the [Mozilla Public License
2.0](https://mozilla.org/MPL/2.0/). Their source headers are preserved.

Build the independent Rust tool before using the root workspace:

    cargo run --locked --manifest-path tools/Cargo.toml -- prepare --fetch

The tool checks the Cargo cache and .wisp for pinned archives and verifies
SHA-256 before extraction. Only --fetch permits downloading missing Servo
archives; these downloads stay in .wisp. With all dependencies cached, use:

    cargo run --offline --locked --manifest-path tools/Cargo.toml -- prepare

A local patch executable is required. The tool stages Rust sources,
manifests and the required PNG under .wisp/kernel-0.9.0. It rejects symlinks
and changed output. Move a stale generated directory aside before applying
updated patches. Cargo registry files are never edited. The [registry package](../../docs/RELEASING.md) already contains these patched sources.

The image cache shares immutable pixels and a renderer key only after
response completion in one pipeline. URLs, network fetches, load timestamps,
status, SVG and animation handling remain independent. The decoder reuses
png 0.18's scanline API. Static RGB8 PNGs outside the fast path, unsupported
layouts, other formats and malformed streams retain the Servo decoder.
WebRender 0.70.1 supplies the frame chunk pool and atlas allocation policies.
Only free chunks can be purged; renderers retain separate GL resources.

Run `cargo test --workspace --release --locked --offline`. For separate
same-content, mixed and distinct-content benchmarks use the headless lab.
