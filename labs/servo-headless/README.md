# Servo headless validation and Rust benchmarks

Run from the checkout root. Follow [the build guide](../../CONTRIBUTING.md) first.
The commands below assume the default target directory. Tests use an ephemeral
loopback server. No external pages, stored profiles or screenshots are required.

## Navigation and input

~~~sh
labs/servo-headless/tools/verify.sh 1000
target/release/wisp-servo-headless 1000 25
~~~

The probe checks DOM contents, native input, promise resolution and recovery,
navigation identity, storage, multiple views and shutdown without a display.
Argument one selects 1–10000 navigations. Argument two optionally clears
history every N navigations; zero retains it. Passing does not establish
absence of leaks.

## Paired process measurements

Build the lab and drivers, keeping the lab outside the measured processes:

~~~sh
export CARGO_TARGET_DIR="$PWD/target"
cargo build --locked --manifest-path tools/Cargo.toml --bin lab
cargo build --release --locked --workspace --all-targets
lab=target/debug/lab
bin=target/release
"$lab" perf .wisp/perf.jsonl 3 cold,warm100,large,spa,actions,wait,promise,animation,cache,churn,resident,batch10,batch32,batch64,promise10 "$bin/examples/perf"
"$lab" memory .wisp/memory.jsonl 3 heavy:1:1,mixed:1:1,unique:1:1,dense:3:1 "$bin/examples/memory"
"$lab" pool .wisp/pool.jsonl 3 0,1,2,4 "$bin/examples/pool_perf" "$bin/wisp-worker"
~~~

Arguments are mode, new output path, run count, comma-separated jobs and
trusted executables. For A/B tests, build identical drivers on each revision
and retain binaries with different names. Run:

~~~sh
"$lab" perf .wisp/pair.jsonl 5 cold,large,batch10 .wisp/before .wisp/after
"$lab" report .wisp/pair.jsonl before after
~~~

The controller alternates order, checks completed work, records build hashes
and rejects mixed builds, unpaired runs or traced rows in comparison reports.
Wall time includes startup and shutdown. CPU and peak RSS are from wait4.
Job time excludes browser startup. Batch P95 measures completion offsets
from job start. Use WISP_PERF_TRACE=1 for separate diagnostic runs only.
The Rust fixtures are a new series; rerun both sides rather than comparing
against records produced with different fixtures or controllers.

## Retained memory and concurrency

Memory jobs use case:pages:batches (1–8 pages, 1–20 batches). One default
page remains live. The controller checks resource counts, distinct encoded
image hashes and page counts. RSS is sampled with ps at the load and close
barriers, then at 250 ms and 2 s. Do not infer retained bytes by subtracting
two peak values. Read time excludes validation and the observation interval.

- small: minimal page. dom: 2,000 cards and 64-square images. images:
  24 full-size images without cards. burst: larger JS buffer. motion: 60 frames.
- heavy, mixed, unique: 24 image URLs with 1, 12 or 24 distinct 1024-square PNGs.
  dense uses 24 nonuniform images. Use pixels:1:1 and inspect:1:1 for separate
  canvas checks, not timing. See the [photographic comparison](../../docs/IMAGE_BENCHMARK.md)
  for the separate storefront study and post-close regression.
- Pool jobs compare a four-page local batch (0) with independent workers.
  Each run checks 24 loopback pages and their computed results. The sampled
  parent-plus-workers RSS may count shared pages twice or miss short peaks.

## Optional profile-guided builds

Set LLVM_PROFDATA to a matching executable and CARGO_TARGET_DIR to an existing
project-local target. Run labs/servo-headless/tools/pgo.sh .wisp/new-training
with a fresh output directory. Compare against an uninstrumented fast build on
held-out workloads. Keep profiles, binaries and raw measurements out of Git.
