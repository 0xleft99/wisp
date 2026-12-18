#!/bin/bash
# Local and CI gate. Populate both locked dependency sets before going offline.
set -eu
cd "$(git rev-parse --show-toplevel)"
unset DISPLAY WAYLAND_DISPLAY
ulimit -c 0
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$PWD/target}"
export CARGO_NET_OFFLINE=true
mkdir -p "$CARGO_TARGET_DIR"
runtime=$(mktemp -d "$(cd "$CARGO_TARGET_DIR" && pwd)/wisp-xdg.XXXXXXXX")
trap 'rmdir "$runtime" || echo "runtime not empty: $runtime" >&2' EXIT
export XDG_RUNTIME_DIR="$runtime"
cargo fmt --manifest-path tools/Cargo.toml -- --check
cargo clippy --manifest-path tools/Cargo.toml --all-targets --locked --no-deps -- -D warnings
cargo test --locked --manifest-path tools/Cargo.toml
cargo run --locked --manifest-path tools/Cargo.toml -- prepare
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --release --locked --no-deps -- -D warnings
cargo test --workspace --release --locked
cargo build --release --locked --workspace --all-targets
bin="$CARGO_TARGET_DIR/release"
"$bin/examples/catalog" win sync
"$bin/examples/catalog" ios async
"$bin/wisp-servo-headless" "${1:-1000}"
cargo build --locked --manifest-path tools/Cargo.toml --bin lab
lab="$CARGO_TARGET_DIR/debug/lab"
"$lab" perf "$runtime/perf.jsonl" 1 cold,batch10 "$bin/examples/perf"
"$lab" memory "$runtime/memory.jsonl" 1 small:1:1 "$bin/examples/memory"
rm "$runtime/perf.jsonl" "$runtime/memory.jsonl"
