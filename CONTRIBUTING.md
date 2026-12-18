# Contributing to Wisp

Start with the [build prerequisites](README.md#quick-start) and install patch for source development. Use the Rust SDK in
[crates/wisp](crates/wisp) and the [application guide](.agents/skills/wisp/SKILL.md).
The two workspaces have separate lockfiles. The tools workspace does not link Servo.

## Build and verify

Run from the repository root with stable Rust, rustfmt, Clippy and patch:

~~~sh
export CARGO_TARGET_DIR="$PWD/target"
cargo run --locked --manifest-path tools/Cargo.toml -- prepare --fetch
cargo run --locked --manifest-path tools/Cargo.toml -- audit --fetch
cargo build --locked --release --workspace --all-targets
labs/servo-headless/tools/verify.sh 1000
~~~

The first two commands verify upstream hashes and print the observer patch for review.
The final command uses cached dependencies, checks formatting and Clippy in both
workspaces, runs tests, exercises sync/async extraction and runs headless navigation
and performance smoke checks. For benchmark controls see the [lab](labs/servo-headless/README.md).

## Pull requests

Target main. Describe the change, tests, and any limits on platform coverage.
Use local fixtures per the [security scope](docs/SECURITY_SCOPE.md). Do not commit
generated overlays, captured pages, secrets, credentials or raw benchmark files.
Preserve upstream notices and document any change to the kernel pins.
