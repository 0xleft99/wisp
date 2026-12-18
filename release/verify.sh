#!/bin/bash
# Verify isolated source packages on a clean release runner.
set -euo pipefail
cd "$(git rev-parse --show-toplevel)"
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$PWD/target}"
case "$CARGO_TARGET_DIR" in /*) ;; *) echo 'Use an absolute CARGO_TARGET_DIR' >&2; exit 2;; esac
if [[ -e dist ]]; then echo 'Move dist aside first.' >&2; exit 2; fi
cargo run --locked --manifest-path tools/Cargo.toml -- dist --fetch
manifest="$PWD/dist/Cargo.toml"
cargo test --locked --release --workspace --manifest-path "$manifest"
# A directory source makes the dependent pair available before either upload.
# Instead of just cargo package's library check, run an application against
# exactly the two compressed registry artifacts.
cargo package --registry crates-io --workspace --locked --manifest-path "$manifest" --no-verify
registry="$PWD/dist/preview"
cargo vendor --versioned-dirs --manifest-path "$manifest" --locked "$registry" >/dev/null
version=$(awk -F'"' '/^version = / { print $2; exit }' dist/wisp-browser/Cargo.toml)
pkg="$CARGO_TARGET_DIR/package"
cargo run --locked --manifest-path tools/Cargo.toml --bin preview -- "$registry" \
  "$pkg/wisp-browser-derive-$version.crate" "$pkg/wisp-browser-$version.crate"
cmp README.md "$registry/wisp-browser-$version/README.md"
mkdir -p dist/consumer/src
cp release/smoke.rs dist/consumer/src/main.rs
cd dist/consumer
printf '[package]\nname="wisp-consumer"\nversion="0.1.0"\nedition="2024"\n[workspace]\n' > Cargo.toml
cfg=(--config 'source.crates-io.replace-with="preview"' --config "source.preview.directory=\"$registry\"")
cargo "${cfg[@]}" add wisp-browser --offline
grep -F "wisp-browser = \"$version\"" Cargo.toml
cargo "${cfg[@]}" run --offline
