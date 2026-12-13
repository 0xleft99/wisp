#!/usr/bin/env bash
# Download Zig 0.16 + Linux V8, then build liblightpanda.so in a native WSL tree.
set -euo pipefail

ROOT="${ROOT:-/mnt/e/browser}"
WORK="${WORK:-$HOME/lp-sdk-build}"
CACHE="${CACHE:-$HOME/.cache/lightpanda-sdk-build}"
ZIG_VER="0.16.0"
V8_TAG="v0.5.4"
V8_VER="14.9.207.35"
export PATH="${HOME}/.cargo/bin:${CACHE}/zig-x86_64-linux-${ZIG_VER}:${PATH}"
export ZIG_GLOBAL_CACHE_DIR="${CACHE}/zig-global"
mkdir -p "${ZIG_GLOBAL_CACHE_DIR}/tmp" "${CACHE}" "${WORK}"

if [[ ! -x "${CACHE}/zig-x86_64-linux-${ZIG_VER}/zig" ]]; then
  echo "downloading Zig ${ZIG_VER}"
  curl -fL "https://ziglang.org/download/${ZIG_VER}/zig-x86_64-linux-${ZIG_VER}.tar.xz" \
    -o "${CACHE}/zig-x86_64-linux-${ZIG_VER}.tar.xz"
  tar -xJf "${CACHE}/zig-x86_64-linux-${ZIG_VER}.tar.xz" -C "${CACHE}"
fi

V8_NAME="libc_v8_${V8_VER}_linux_x86_64.a"
if [[ ! -f "${CACHE}/${V8_NAME}" ]]; then
  echo "downloading ${V8_NAME}"
  curl -fL "https://github.com/lightpanda-io/zig-v8-fork/releases/download/${V8_TAG}/${V8_NAME}" \
    -o "${CACHE}/${V8_NAME}"
fi

echo "syncing sources ${ROOT} -> ${WORK}"
rm -rf "${WORK}"
mkdir -p "${WORK}"
tar -C "${ROOT}" \
  --exclude='.zig-cache' \
  --exclude='zig-out' \
  --exclude='src/rust/target' \
  --exclude='sdk/lightpanda/target' \
  --exclude='.lp-cache' \
  --exclude='dist' \
  -cf - . | tar -C "${WORK}" -xf -

mkdir -p "${WORK}/.lp-cache/prebuilt-v8/${V8_TAG}"
cp -f "${CACHE}/${V8_NAME}" "${WORK}/.lp-cache/prebuilt-v8/${V8_TAG}/${V8_NAME}"
mkdir -p "${WORK}/v8"
ln -sfn "${CACHE}/${V8_NAME}" "${WORK}/v8/libc_v8.a"

echo "zig $(zig version)"
echo "cargo $(cargo --version)"
cd "${WORK}"
zig build lib -Doptimize=ReleaseFast -Dprebuilt_v8_path=v8/libc_v8.a
strip --strip-unneeded "${WORK}/zig-out/lib/liblightpanda.so"

mkdir -p "${ROOT}/dist/sdk"
bash "${WORK}/sdk/lightpanda/scripts/package-lib.sh" x86_64 linux
mkdir -p "${ROOT}/dist/sdk"
cp -f "${WORK}/dist/sdk/lightpanda-x86_64-linux.zip" "${ROOT}/dist/sdk/"
echo "OK ${ROOT}/dist/sdk/lightpanda-x86_64-linux.zip"
