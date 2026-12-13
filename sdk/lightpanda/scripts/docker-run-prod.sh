#!/bin/bash
set -euo pipefail
export PATH="/usr/local/cargo/bin:${PATH}"
apt-get update -qq
DEBIAN_FRONTEND=noninteractive apt-get install -y -qq build-essential xz-utils >/dev/null
sed -i 's/\r$//' /host/sdk/lightpanda/scripts/docker-prod-lib.sh
echo "cargo $(cargo --version)"
echo "cc $(cc --version | head -1)"
bash /host/sdk/lightpanda/scripts/docker-prod-lib.sh
export LIGHTPANDA_LIB_DIR=/host/sdk/lightpanda/target/release
cargo build --release --manifest-path /host/sdk/lightpanda/Cargo.toml --example tianyancha_register --example hub
echo "==== artifacts ===="
ls -lh /host/sdk/lightpanda/target/release/liblightpanda.so
ls -lh /host/sdk/lightpanda/target/release/hub || true
ls -lh /host/sdk/lightpanda/target/release/examples/ || true
echo SIZE_DONE
