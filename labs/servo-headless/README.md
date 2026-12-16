# Servo headless integration test

Run from the checkout root on macOS or Linux, with the native build dependencies for Servo 0.9.0:

    cargo build --manifest-path labs/servo-headless/Cargo.toml --release --locked
    env -u DISPLAY -u WAYLAND_DISPLAY /usr/bin/time -l target/release/wisp-servo-headless 1000

Use GNU time -v on Linux. Argument: 1–10000 sequential navigations in a single WebView. The probe binds a temporary loopback origin. It checks initial frame delivery, DOM contents, trusted mouse and keyboard events, promise settlement, rejection and timeout recovery, per-navigation document identity, cookies, local and session storage, and two independent views followed by shutdown. No image readback. A completed run does not establish zero leaks or support for arbitrary pages.

For the complete offline release check after dependencies are cached, run `labs/servo-headless/tools/verify.sh 1000`. This also runs the public SDK contracts, owner queue checks, Rust formatting and lint, and the compatibility path tests. Use the same CARGO_TARGET_DIR for all steps.

Optional second argument: clear the back-forward history every N navigations (0, the default, retains history). Compare the same release binary with arguments 1000 0 and 1000 25. The probe checks that clearing leaves exactly one entry, preserves the document, and does not lose cookies or origin storage. This is a history policy experiment, not a recommended memory optimization.

## Auditing the Servo response observer

Run `python3 labs/servo-headless/tools/check_vendor.py /path/to/servo-net-traits-0.9.0.crate` with the original crate archive. This reads the archive without unpacking or executing its contents, checks the pinned SHA-256, compares all 15 Rust source files and prints the manifest and two source insertions as a unified diff. The audit is a development tool, not a runtime dependency. Exercise the full response contract with `cargo test --locked --release -p wisp --test navigation`.
