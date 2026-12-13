#!/usr/bin/env bash
# Production liblightpanda.so + wisp --release, from a Linux container.
# Host bind is /host (the repo). Zig caches stay on a Linux volume.
set -euo pipefail

HOST="${HOST:-/host}"
WORK="${WORK:-/work}"
CACHE="${CACHE:-/cache}"
ZIG_DIR="${CACHE}/zig-0.16.0"
export PATH="${ZIG_DIR}:/usr/local/cargo/bin:${PATH}"
export ZIG_GLOBAL_CACHE_DIR="${CACHE}/global"
export ZIG_LOCAL_CACHE_DIR="${CACHE}/local"
export CARGO_HOME="${CACHE}/cargo"
mkdir -p "${ZIG_GLOBAL_CACHE_DIR}" "${ZIG_LOCAL_CACHE_DIR}" "${CARGO_HOME}" "${WORK}"

if [[ ! -x "${ZIG_DIR}/zig" ]]; then
  echo "unpacking Zig 0.16.0"
  mkdir -p "${ZIG_DIR}"
  tar -xJf "${HOST}/.lp-cache/zig-x86_64-linux-0.16.0.tar.xz" -C /tmp
  mv /tmp/zig-x86_64-linux-0.16.0/* "${ZIG_DIR}/"
fi

if [[ ! -d "${ZIG_GLOBAL_CACHE_DIR}/p" && -d "${HOST}/.lp-cache/docker-zig-global/p" ]]; then
  echo "seeding zig global cache"
  cp -a "${HOST}/.lp-cache/docker-zig-global/." "${ZIG_GLOBAL_CACHE_DIR}/"
fi

echo "syncing sources -> ${WORK}"
tar -C "${HOST}" \
  --exclude='.git' \
  --exclude='.zig-cache' \
  --exclude='zig-out' \
  --exclude='sdk/lightpanda/target' \
  --exclude='sdk/lightpanda/.cargo-docker' \
  --exclude='src/rust/target' \
  --exclude='.lp-cache/toolchains' \
  --exclude='.lp-cache/docker-zig-global' \
  --exclude='dist' \
  --exclude='v8' \
  -cf - . | tar -C "${WORK}" -xf -

mkdir -p "${WORK}/.lp-cache/prebuilt-v8/v0.5.4" "${WORK}/v8"
cp -f "${HOST}/.lp-cache/prebuilt-v8/v0.5.4/libc_v8_14.9.207.35_linux_x86_64.a" \
  "${WORK}/.lp-cache/prebuilt-v8/v0.5.4/"
ln -sfn "${WORK}/.lp-cache/prebuilt-v8/v0.5.4/libc_v8_14.9.207.35_linux_x86_64.a" \
  "${WORK}/v8/libc_v8.a"

cd "${WORK}"
echo "zig $(zig version)"
echo "cargo $(cargo --version)"
zig build lib -Doptimize=ReleaseFast -Dprebuilt_v8_path=v8/libc_v8.a
strip --strip-unneeded zig-out/lib/liblightpanda.so
ls -lh zig-out/lib/liblightpanda.so

mkdir -p "${HOST}/sdk/lightpanda/target/release" "${HOST}/sdk/lightpanda/target/debug" "${HOST}/zig-out/lib"
cp -f zig-out/lib/liblightpanda.so "${HOST}/sdk/lightpanda/target/release/liblightpanda.so"
cp -f zig-out/lib/liblightpanda.so "${HOST}/sdk/lightpanda/target/debug/liblightpanda.so"
cp -f zig-out/lib/liblightpanda.so "${HOST}/zig-out/lib/liblightpanda.so"

export LIGHTPANDA_LIB_DIR="${WORK}/zig-out/lib"
export LIGHTPANDA_SKIP_BUILD=0
cargo build --release --manifest-path sdk/lightpanda/Cargo.toml --example hub
cp -f sdk/lightpanda/target/release/examples/hub "${HOST}/sdk/lightpanda/target/release/hub" || true
LIGHTPANDA_LIB_DIR="${WORK}/zig-out/lib" ./sdk/lightpanda/target/release/examples/hub
echo "OK $(ls -lh zig-out/lib/liblightpanda.so | awk '{print $5}')"
