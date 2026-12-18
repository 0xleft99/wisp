#!/bin/sh
# Offline acceptance after provisioning the locked dependency set.
set -eu
cd "$(git rev-parse --show-toplevel)"
unset DISPLAY WAYLAND_DISPLAY
ulimit -c 0
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$PWD/target}"
# Use a private short-lived runtime path; never connect to the caller's desktop.
mkdir -p "$CARGO_TARGET_DIR"
runtime=$(mktemp -d "$(cd "$CARGO_TARGET_DIR" && pwd)/wisp-xdg.XXXXXXXX")
trap 'rmdir "$runtime" || echo "runtime not empty: $runtime" >&2' EXIT
export XDG_RUNTIME_DIR="$runtime"
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --release --locked --offline --no-deps -- -D warnings
cargo test --workspace --release --locked --offline
cargo test --manifest-path sdk/lightpanda/Cargo.toml --lib --release --locked --offline
cargo build --manifest-path sdk/lightpanda/Cargo.toml --example basic --release --locked --offline
cargo build --release --locked --offline -p wisp-servo-headless
probe="$CARGO_TARGET_DIR/release/wisp-servo-headless"
wc -c "$probe"
case "$(uname -s)" in
    Darwin) otool -L "$probe"; /usr/bin/time -l "$probe" "${1:-1000}" ;;
    Linux) /usr/bin/time -v "$probe" "${1:-1000}" ;;
    *) "$probe" "${1:-1000}" ;;
esac
