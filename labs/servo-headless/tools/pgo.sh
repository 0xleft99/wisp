#!/bin/sh
# Offline, workspace-only profile guided optimization. Use a fresh output directory.
set -eu
cd "$(git rev-parse --show-toplevel)"
test -x "$LLVM_PROFDATA"
test -d "$CARGO_TARGET_DIR"
out=$1
case "$out" in .wisp/*) ;; *) exit 2;; esac
case "$out" in *..*) exit 2;; esac
mkdir "$out"
export WISP_PGO_DIR="$PWD/$out"
mkdir "$out/raw"
cargo build --locked --offline --manifest-path tools/Cargo.toml --bin lab
export RUSTC_WORKSPACE_WRAPPER="$PWD/labs/servo-headless/tools/pgo-rustc.sh"
export CARGO_NET_OFFLINE=true
export WISP_PGO_PHASE=train
cargo build --profile fast --offline --locked -p wisp --example perf
export LLVM_PROFILE_FILE="$WISP_PGO_DIR/raw/%m-%p.profraw"
"$CARGO_TARGET_DIR/debug/lab" perf "$out/training.jsonl" 1 cold,warm100,large,spa,actions,wait,promise,animation,cache,churn,batch10,promise10 "$CARGO_TARGET_DIR/fast/examples/perf"
unset LLVM_PROFILE_FILE
"$LLVM_PROFDATA" merge -o "$out/wisp.profdata" "$out"/raw/*.profraw
"$LLVM_PROFDATA" show "$out/wisp.profdata"
export WISP_PGO_PHASE=use
cp "$RUSTC_WORKSPACE_WRAPPER" "$out/apply-rustc.sh"
export RUSTC_WORKSPACE_WRAPPER="$WISP_PGO_DIR/apply-rustc.sh"
cargo build --profile fast --offline --locked -p wisp --example perf
cp "$CARGO_TARGET_DIR/fast/examples/perf" "$out/perf-pgo"
