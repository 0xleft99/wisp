# Servo headless integration test

Run from the checkout root on macOS or Linux, with the native build dependencies for Servo 0.9.0:

    python3 vendor/kernel/prepare.py
    cargo build --manifest-path labs/servo-headless/Cargo.toml --release --locked
    env -u DISPLAY -u WAYLAND_DISPLAY /usr/bin/time -l target/release/wisp-servo-headless 1000

Use GNU time -v on Linux. Argument: 1–10000 sequential navigations in a single WebView. The probe binds a temporary loopback origin. It checks initial frame delivery, DOM contents, trusted mouse and keyboard events, promise settlement, rejection and timeout recovery, per-navigation document identity, cookies, local and session storage, and two independent views followed by shutdown. No image readback. A completed run does not establish zero leaks or support for arbitrary pages.

For the complete offline release check after dependencies are cached, run `labs/servo-headless/tools/verify.sh 1000`. This also runs the public SDK contracts, owner queue checks, Rust formatting and lint, and the compatibility path tests. Use the same CARGO_TARGET_DIR for all steps.

Optional second argument: clear the back-forward history every N navigations (0, the default, retains history). Compare the same release binary with arguments 1000 0 and 1000 25. The probe checks that clearing leaves exactly one entry, preserves the document, and does not lose cookies or origin storage. This is a history policy experiment, not a recommended memory optimization.

## Auditing the Servo response observer

Run `python3 labs/servo-headless/tools/check_vendor.py /path/to/servo-net-traits-0.9.0.crate` with the original crate archive. This reads the archive without unpacking or executing its contents, checks the pinned SHA-256, compares all 15 Rust source files and prints the manifest and two source insertions as a unified diff. The audit is a development tool, not a runtime dependency. Exercise the full response contract with `cargo test --locked --release -p wisp --test navigation`.

## Local performance comparison

Build the same public SDK driver on both revisions: cargo build --offline --locked --release -p wisp --example perf. Preserve copies with distinct names. Run python3 labs/servo-headless/tools/perf.py OUTPUT.jsonl BEFORE AFTER --runs 5. The script only accepts built-in synthetic workloads. The server is outside the measured process, supports persistent connections and emits a cacheable stylesheet. Compare medians by case; wall_ms includes startup and teardown, job_ms excludes launch and teardown, cpu_ms is user + system time, rss_mib is the per-child high-water mark. Do not sum overlapping trace spans. For 64 pages use --cases batch64. Set WISP_PERF_TRACE=1 only in separate diagnostic runs.

The opt-in fast Cargo profile uses ThinLTO and speed optimization without changing features. To train and rebuild the native workspace crates on local fixtures, set LLVM_PROFDATA to a matching LLVM executable and CARGO_TARGET_DIR to an existing project-local target. Run labs/servo-headless/tools/pgo.sh .lp-cache/NEW_OUTPUT. Measure the resulting perf-pgo against an uninstrumented fast binary on held-out workloads. No profiles, raw output, target directory or executable belong in Git.

For example, use a fresh output filename and two copies of the driver:

```sh
python3 labs/servo-headless/tools/perf.py .lp-cache/pair.jsonl .lp-cache/before .lp-cache/after --runs 4
python3 labs/servo-headless/tools/perf_report.py .lp-cache/pair.jsonl before after
```

The driver checks content, action names, navigation count where applicable and trusted input on the animation fixture. The report compares completed work and rejects mixed builds, missing pairs and traces. Keep performance reports local. A high concurrency setting trades peak memory and connections for throughput; size it from measurements of actual page complexity.

### Repeated views and process scaling

Use the same perf driver on both versions. Add `--cases resident churn warm100`
to compare 100 short-lived views alongside a live anchor, 100 standalone
views and 100 same-view navigations. For diagnostics only, compare
`WISP_PERF_TRACE=1` counts for surface allocations, reuse, active polls,
skipped polls, native history synchronization, JSON bytes and event turns.

Build the optional CPU fixture and trusted worker together:

    cargo build --locked --release --offline -p wisp --bin wisp-worker --example pool_perf
    python3 labs/servo-headless/tools/pool_perf.py .lp-cache/pool-results.jsonl target/release/examples/pool_perf target/release/wisp-worker

Use fresh output paths; adjust the target directory when overridden.
Zero workers uses four local pages; 1/2/4 use independent stores. Each run
reads 24 distinct local pages, checks the computed checksum and input order,
and counts origin visits. Batch time excludes pool construction; wall includes
process startup and teardown. The sampled sum of resident sets includes the
parent, may count shared memory more than once and can miss transient peaks.

### Peak and post-close RSS

See the [photographic storefront comparison](../../docs/IMAGE_BENCHMARK.md)
for real image workloads and a post-close regression. The commands below
exercise synthetic fixtures, not the photo replay.

Build `cargo build --release --offline --locked -p wisp --example memory` on
each revision using the same driver. Keep two differently named binaries.
Run `python3 labs/servo-headless/tools/memory.py result.jsonl BEFORE AFTER --runs 5 --jobs heavy:1:1 heavy:3:1 heavy:1:5 motion:1:1`.
Each job is case:concurrency:batches. Requires Python 3 and ps on macOS/Linux.
The loopback origin sends a stylesheet, script and, except on small, 24 distinct
PNG URLs. Heavy uses 2,000 cards and 1024-square images; dom uses the same
cards and 64-square images. Motion includes 60 animation callbacks. Burst
touches an additional 104 MiB in the page. Never compare different jobs as a
before/after pair. The controller checks counts, the driver checks natural sizes,
computed style, text and actions, drops the documents and explicitly closes
all test views. An unused default handle and the engine remain alive.

Read time includes opening pages and extracting content, not external RSS
sampling or verification. Throughput is completed reads per read-phase second.
CPU covers the full child lifetime, including shutdown and idle maintenance.
Peak is the OS process high-water mark. The live RSS samples use ps at the
close barrier and after 250 ms and two seconds. Do not subtract a high-water
mark from another high-water mark to infer retained bytes.

### Image identity and renderer lifetime

Run `python3 vendor/kernel/prepare.py` before building. Use the same
memory driver on both revisions. The original heavy case has 24 HTTP
image responses but **one** distinct body. Use
`--jobs heavy:1:1 mixed:1:1 unique:1:1 heavy:3:1 unique:3:1` for
1/12/24 distinct 1024×1024 RGB images per document. The server checks
encoded-body digests. `pixels:1:1` adds a separate Canvas2D color check,
not a throughput case. Do not enable WISP_PERF_TRACE during timing.
In diagnostic runs WISP_RASTER and WISP_TEXTURE report the number of
scanline decodes, hits, new registrations and aliases; a registration
is not proof of a GPU upload for offscreen content.

### Nonuniform raster workloads

In addition to unique (24 distinct solid-color images), use
`--jobs dense:1:1 dense:3:1 dense:1:5`. Each dense document loads 24
different 1024×1024 PNGs. Every scanline differs from every other one
in the same image. The synthetic gradient uses the PNG Sub filter; this is
a controlled pixel-storage test, not a photographic or WAN workload.
Run `inspect:1:1` separately to verify the four corners and an interior
pixel on all 24 full-resolution canvases. Do not combine its memory usage
with the read-only samples. WISP_UPLOAD reports actual WebRender buffer
locks and retained staging capacity only when trace collection is enabled.
