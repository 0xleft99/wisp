#!/bin/bash
set -euo pipefail
export PATH="/usr/local/cargo/bin:${PATH}"
export LIGHTPANDA_LIB_DIR=/host/zig-out/lib
export CARGO_TARGET_DIR=/tmp/wisp-out
test -f "${LIGHTPANDA_LIB_DIR}/liblightpanda.so"
apt-get update -qq
DEBIAN_FRONTEND=noninteractive apt-get install -y -qq build-essential >/dev/null
cargo build --release --manifest-path /host/sdk/lightpanda/Cargo.toml --example tianyancha_register --example hub
mkdir -p /host/sdk/lightpanda/target/release/examples
cp -f /tmp/wisp-out/release/examples/tianyancha_register /host/sdk/lightpanda/target/release/examples/
cp -f /tmp/wisp-out/release/examples/hub /host/sdk/lightpanda/target/release/examples/
cp -f /tmp/wisp-out/release/examples/hub /host/sdk/lightpanda/target/release/hub
echo "==== linux artifacts ===="
ls -lh "${LIGHTPANDA_LIB_DIR}/liblightpanda.so" /tmp/wisp-out/release/examples/hub /tmp/wisp-out/release/examples/tianyancha_register
echo SIZE_DONE
