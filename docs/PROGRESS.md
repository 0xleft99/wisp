# Browser validation checkpoints

## 2026-12-18 — Photographic storefront replay

[Paired measurements](IMAGE_BENCHMARK.md) cover 117 photographs, 540 reads
and a separate live-worker test. Three-page peak RSS decreased 7.4–16.8%.
Throughput changes did not consistently repeat. After three apparel pages
closed, worker RSS at two seconds rose from 186.3 to 348.0 MiB. The gap
persisted at ten seconds. These measurements include local workspace edits.

## 2026-12-18 — Full-resolution RGB planes and concurrent starts

Baseline 62cd1278e plus existing workspace changes. Darwin arm64, release,
same driver on both builds, five alternating pairs. Each page loads 24
distinct 1024×1024 PNGs. Dense uses different scanlines throughout; unique
uses a different solid color per image. CPU includes the child process
lifetime. Read rate excludes setup, validation and the post-close wait.

| Images and pages | Read ms | CPU ms | Pages/s | Peak RSS MiB | RSS at +2 s MiB |
|---|---:|---:|---:|---:|---:|
| Dense, one | 207.41 → 169.37 | 393.59 → 382.41 | 4.82 → 5.90 | 281.06 → 255.08 | 144.95 → 145.42 |
| Dense, three | 325.01 → 325.77 | 1193.43 → 1180.02 | 9.23 → 9.21 | 679.05 → 605.86 | 267.78 → 274.56 |
| Solid, one | 165.24 → 166.56 | 353.24 → 346.45 | 6.05 → 6.00 | 274.47 → 181.58 | 144.22 → 144.45 |
| Solid, three | 403.29 → 358.00 | 1209.89 → 1096.39 | 7.44 → 8.38 | 671.45 → 382.03 | 264.75 → 261.58 |
| Dense, five successive | 834.83 → 791.88 | 1825.74 → 1770.75 | 5.99 → 6.31 | 291.59 → 277.69 | 266.69 → 249.34 |
| Solid, five successive | 634.11 → 611.56 | 1443.17 → 1362.64 | 7.89 → 8.18 | 294.16 → 199.56 | 267.88 → 174.80 |

Separate inspection checked all 24 source dimensions and full-size Canvas
corner and interior pixels. A high-entropy full-plane test compares every
byte. A three-page trace recorded 72 upload locks, each renderer retaining
at most one 4 MiB scratch buffer. Repeated scanlines affect memory savings;
the solid-color result is not representative of photographs.

The same ordinary batch binaries were compared in 20 pairs per width:
10 pages 28.43 → 28.84 pages/s, 32 pages 40.92 → 40.86, 64 pages
41.99 → 42.83. The first resident series overlapped another build and
had large outliers. All samples were retained. Reducing admission to one
cold start at four active views did not help at 64 pages. Keep two starts
per turn; the configured concurrency ceiling is unchanged. These are local
observations, not a guarantee of higher throughput at every width.

## 2026-12-18 — Raster and renderer overlays

Compared against 5d5b28656 plus the pre-existing workspace edits, same
release driver, macOS ARM64, five alternating pairs. Each page requests
24 independent 1024×1024 RGB PNGs plus the same CSS, script and 2000 cards.
All 24 requests and the expected number of distinct hashes are required.
CPU is process user + system; read time excludes engine startup and the
post-close observation interval. RSS values are MiB. See the headless lab.

| Distinct bodies / pages | Read ms | CPU ms | Pages/s | Peak RSS | RSS 2 s after close |
|---|---:|---:|---:|---:|---:|
| 1 / 1 | 158.47 → 181.45 | 367.46 → 307.15 | 6.31 → 5.51 | 283.25 → 174.95 | 144.02 → 144.36 |
| 12 / 1 | 154.25 → 145.03 | 352.59 → 313.74 | 6.48 → 6.90 | 282.52 → 228.27 | 143.98 → 142.95 |
| 24 / 1 | 155.49 → 151.53 | 355.68 → 361.28 | 6.43 → 6.60 | 279.67 → 276.86 | 144.12 → 144.56 |
| 1 / 3 concurrent | 305.46 → 277.40 | 1095.26 → 762.39 | 9.82 → 10.81 | 664.52 → 352.39 | 270.81 → 260.42 |
| 24 / 3 concurrent | 328.45 → 342.39 | 1130.10 → 1152.06 | 9.13 → 8.76 | 685.08 → 675.31 | 269.25 → 273.06 |
| 1 / 5 successive | 582.96 → 555.68 | 1340.89 → 1013.38 | 8.58 → 9.00 | 296.02 → 185.72 | 274.86 → 172.89 |
| 24 / 5 successive | 574.65 → 579.11 | 1346.12 → 1340.91 | 8.70 → 8.63 | 295.33 → 288.41 | 274.28 → 266.84 |

The earlier heavy fixture used identical image data. Peak reductions are
therefore content-dependent, not a universal speed or memory improvement.
Separate instrumented runs recorded 1/12/24 registrations respectively;
Canvas readback of all 24 individual colors passed. Static, alpha, malformed,
animated, concurrent ownership, isolation and final-release cases are tested.
A renderer registration need not cause a physical upload for offscreen pixels.

## 2026-12-18 — Heavy page resource lifetime

Compared against 4149ea2fa with the existing working changes, Darwin arm64,
Release, identical resolved runtime features. Each view uses 2000 cards and
24 independent 1024-square PNGs at 48 CSS pixels. Checked natural dimensions,
CSS, text, controls, resource counts and all 60 animation callbacks in motion.
Five alternating pairs; process RSS in MiB, CPU in ms for the whole process.
The engine remains alive for both post-close measurements.

| Load | Read ms | Pages/s | CPU ms | Peak RSS | At close | Two seconds later |
|---|---:|---:|---:|---:|---:|---:|
| 1 page | 160.49 → 156.93 | 6.23 → 6.37 | 366.95 → 357.67 | 283.83 → 280.27 | 283.55 → 280.14 | 156.88 → 144.95 |
| 2 concurrent | 239.09 → 221.31 | 8.36 → 9.04 | 742.71 → 717.23 | 479.75 → 476.02 | 443.91 → 446.55 | 239.09 → 211.44 |
| 3 concurrent | 316.33 → 302.19 | 9.48 → 9.93 | 1106.27 → 1098.92 | 671.23 → 667.16 | 521.27 → 540.80 | 297.53 → 274.64 |
| 5 successive views | 612.34 → 579.95 | 8.17 → 8.62 | 1381.43 → 1348.92 | 297.66 → 294.84 | 296.89 → 294.02 | 289.41 → 273.72 |
| Motion | 1199.66 → 1189.05 | 0.83 → 0.84 | 920.51 → 908.71 | 283.58 → 287.09 | 283.31 → 286.80 | 157.25 → 144.42 |

Immediate RSS can be higher because native teardown is asynchronous. Expiry
reduces idle retention, not the size of decoded live images. In a separate
fixed-content archived-reader comparison, changing image dimensions alone
added about 119 MiB; the three matched heavy-page builds were within 3 MiB.
Historical public peaks cannot be attributed from different pages or process
traces without matched assets and per-phase sampling. A native font-service
startup crash occurred in an older reader during diagnosis. The new macOS
initialization orders font registry setup before the first software context;
this does not prove all native startup crashes are resolved.

## 2026-12-18 — Scheduling, view recycling and process workers

Release vs the previous working tree on macOS arm64, same local origins,
features and viewport. Six interleaved pairs, median wall ms and peak RSS
MiB. See the headless lab for the workload definitions and commands.

| Workload | Wall before → after | RSS before → after |
|---|---:|---:|
| Cold read | 73.03 → 69.48 | 67.86 → 67.78 |
| 100 new pages with an open anchor | 1457.44 → 829.56 | 84.23 → 84.75 |
| 100 new pages without an anchor | 745.76 → 705.56 | 73.70 → 74.20 |
| 15k elements | 194.69 → 196.94 | 157.79 → 155.14 |
| Delayed large document | 624.88 → 632.44 | 161.92 → 160.23 |
| 10 action lists | 187.93 → 167.48 | 146.53 → 143.95 |
| 32 concurrent pages | 798.80 → 800.05 | 283.85 → 280.70 |
| 64 concurrent pages | 1625.09 → 1514.17 | 522.31 → 508.46 |

At 64 pages, batch throughput went from 39.85 to 42.90 pages/s. At 32 it
was effectively unchanged. Separate diagnostic runs observed 99 surface
reuses with an anchor, 140 → 94 owner turns during a DOM wait, and
837525 → 497321 bridge bytes for the large document. Bridge bytes are
not resident memory. No resource masks or smaller viewports were used.

Under eight-process pressure with tracing off, one of 60 baseline
100-navigation runs failed with Unverified versus zero of 60 updated
runs. In a separate instrumented trial the new barrier observed two late
history commits over 4800 navigations. This is bounded evidence, not proof
that all navigation failures are impossible. A separate 256-step test
checks query, title, body, 200/201/403 status and exactly-once transport.

For 24 independent CPU pages, one, two and four workers delivered 12.71,
23.46 and 38.72 pages/s with sampled aggregate RSS of 103, 176 and 318 MiB.
Four pages in the same process delivered 37.43 pages/s at 95 MiB. Prefer
the single engine when the small throughput difference does not warrant
extra store isolation and memory. This is not a public network benchmark.

The initial asynchronous worker fixture returned Loading with an iframe.
Both worker modes now share the document readiness barrier. A macOS
SystemFontService SIGSEGV in the async test was not reproduced in 24
independent retries or the subsequent full run; the native cause remains open.

## 2026-12-16 — polling across a document replacement

Correction: the earlier public refusal was one observation, not an invariant of
the network or the browser. Later observations included a second completed load
with HTTP 200. They do not isolate the cause of the different public outcomes.

The loopback test `navigation_poll` holds the second response at the server.
Before the fix, a title read returned the previous title with two requests but
one completion; a condition wait could also fail with a replaced evaluation.
The SDK now rejects one-shot reads during that interval and resumes explicit
waits under the original deadline. Idle, one read, a local getter, 250 ms polling,
a pending Promise and a trusted button click each reached the new title with
two main requests and two completed loads. This does not reproduce or explain
the remote error page. No public page was requested for this checkpoint.

## 2026-12-15 — headless environment and Core

Parent `4f9ead1d4`, implementation `a5286a4ac`. Darwin arm64, Zig 0.16.0, Rust 1.100.1, cached V8. Verified from a clean archive, isolated from the installed engine. No production configuration or external page tests.

- Reproduced the iframe load counter panic, missing initial document origin and stale timing assumptions. The Frames group, message destination tests, popup storage, load-event meta refresh and image cache completion now pass locally. Fixed an independent gzip writer initialization assertion reproduced on the parent.
- Local SDK/CLI fixture: nonempty semantic text, external style, nested document and worker replies, Fetch, button action, resource opt-out, document content checks, separate challenge/denial/rate-limit responses. A local synthetic page is not acceptance on an external site.
- The unfiltered Zig run is **not green**. After correcting the earlier aborts, the unfiltered run reported element geometry, HTTP header, console and media-query failures and stopped making progress. It was interrupted after two minutes. Parent comparisons also reproduced failures in these areas. Some filters select multiple tests; a green filtered run is not a full browser compatibility score.
- Rust library suite: 63/63 default and 50/50 minimal. The default TLS loopback test aborted under an additional OS network sandbox; the isolated loopback rerun and the complete offline Cargo library run succeeded outside that sandbox.
- Changed Zig files pass syntax and format checks after CRLF normalization. The repository format command still reports the same 489 paths as the parent. No bulk line-ending rewrite.
- Full shared library built successfully. Direct Full standalone CLI compilation terminated in the Zig compiler with BUS/SEGV even on serial retries. No Full CLI binary was accepted.

## Measurements

A single macOS machine, same local driver and fixture. Full uses ReleaseFast; Core uses ReleaseSmall. These are delivery-profile comparisons, not an isolated estimate of feature pruning. Library and CLI are alternative deployment units.

| Metric | Full | Core | Outcome |
| --- | ---: | ---: | --- |
| Shared library | 87,982,608 B | 77,555,456 B | −11.85%, below 20% goal |
| Median peak RSS, five single-workload processes | 44,089,344 B | 43,139,072 B | −2.16%, below 15% goal |
| Engine startup P95, 20 processes | 112.47 ms | 106.50 ms | Core +4.44% vs parent 101.98 ms |
| 100 navigations, peak RSS | 46,333,952 B | 44,253,184 B | Both completed |

Core CLI: 69,638,728 bytes. Core used JS heap at navigations 10 and 100: 1,736,544 and 1,739,708 bytes. This is not a longitudinal RSS or leak guarantee. The CLI semantic-output check, two SDK probes and 30 focused Zig filters are the local acceptance gate. Neither the Linux build nor public site acceptance was verified. See [remaining work](NEXT.md).

## 2026-12-16 — Core V2

Parent `3e89f7a78`; browser and SDK changes `60f084fc6`, `4214c1886`. Rebuilt the arm64 macOS Core CLI and shared library in ReleaseSmall mode with Zig 0.16.0 and Rust 1.100.1. Existing V8/native dependencies are retained. Added Rust and Zig code only to the implementation; JavaScript is test-page content.

### Results

- The focused matrix reported 121 passing test executions across 45 filters. These are not a full-suite result. The Rust SDK library tests passed with default features (63) and the minimal system profile (50).
- Fixed and fractional grid tracks, row/column spans, flex wrap, resize, text measurement, nested clipping and hit tests were exercised. The streaming test forks an open body, enqueues a second chunk later, checks independent consumption, propagates errors and cancels both branches.
- Service-worker lifecycle tests used JavaScript MIME responses from the loopback server, including a failed installation. The HTTP fixture previously served scripts as JSON. The SDK exercised a registration, cached response, navigation to another document, worker restoration, unregister and cache deletion. Cache and registration state are session-local.
- Verified the CLI and SDK with a semantic package fixture, ten HTTP outcome cases, the environment fixture and 100 ordinary page navigations. Exit code zero alone is not an application-level success.
- The unfiltered Zig runner hit its 120-second limit. Separate runs on parent and candidate both failed the same eight selected groups: CSS property access, console expectations, document writing (12-second limit), MessageEvent, two HTTP-header groups, XHR and Fetch. Matching exits do not rule out other regressions.
- One public read of SITE_A returned HTTP 403, classified as `challenge` in 1,886 ms. With `--fail-on-http-error`, the CLI exited 22. The 384-byte Markdown contained no package name, version or README. No verification interaction or second request was attempted. This does not identify a missing browser API.

### Footprint

Same arm64 machine and local workload, alternating old/new Core libraries with the previous compatible driver. The driver does not load both libraries in one process.

| Metric | Core V1 | Core V2 |
| --- | ---: | ---: |
| Standalone CLI | 69,638,728 B | 70,867,608 B |
| Shared library | 77,555,456 B | 78,826,432 B |
| Launch P95, 20 fresh processes | 41.98 ms | 45.30 ms |
| Median peak RSS, five fixture processes | 41.19 MiB | 41.78 MiB |
| Peak RSS, 100 navigations | 42.25 MiB | 42.36 MiB |

The CLI and the shared library are alternatives. No Linux or Full-profile release claim is made here. See [next gates](NEXT.md).

## 2026-12-16 — paired document comparison on Darwin arm64

Parent `20f0f51d9`, implementation `ffc4f1f89` and `193296b75`. Same machine, matching HTTPS proxy configuration. Public egress IP equality was not independently verified. A single plain navigation in a visible reference browser (fresh profile, major 159) and in the parent Core each returned HTTP 403, without package content. Only Core identified a challenge. No interaction, retry, response replay or site-specific change was made. These responses cannot establish a missing browser API as the cause. The rebuilt engine was tested on loopback only.

- Three synthetic HTML fixtures were each served byte-for-byte to the visible browser and both CLI builds. The parent differed on 7/17 document, 6/7 edge and 2/4 coordinate/event groups. The rebuilt CLI matched all 28 groups. Three separate checks confirmed hidden text vs. DOM text, resolved vs. inline color and property presence. These are selected DOM reads, not a browser-wide compatibility score.
- `make test F="StyleManager: browser document comparison"` replays all three fixtures against checked-in reference values. The focused matrix passed 190 test invocations across 55 filters, including Markdown and semantic extraction. Separate per-file Element checks passed 33/34 vs. 32/34 on the parent. Both failed `position.html` and a separate MessageEvent group. This is not a passing full-suite run.
- Core ReleaseSmall: standalone CLI 70,886,952 B, alternative shared library 78,845,984 B; no additional production dependency. The existing Rust driver exercised the CLI and the new library, including 100 session navigations.
- A local package page kept version, installation, README and explicitly visible child text in Markdown and both semantic outputs, while excluding hidden links and text. A follow-up fixture separated layout offsets from translated client rectangles and exercised a 240px containing block. Two one-shot listeners on the same window both received the first queued message in the reference browser and both Core builds. The legacy message test does not isolate its listeners.
- Alternating builds on the same machine: parent vs. rebuilt SDK launch P95 46.13 vs. 45.70 ms (20 fresh processes), median peak RSS 41.17 vs. 40.81 MiB (5 fresh local-page runs). These small samples do not establish a speedup.

## 2026-12-16 — Fetch lifecycle, transport and scrollports

Parent `debca6803`, Fetch `b20253f22`, scroll `690cd3464`. Darwin arm64. The existing visible browser session and a fresh visible session agreed on four synthetic loopback documents. Both CLI builds read the identical HTML bytes. Each group may contain multiple values; the counts measure these probes only.

| Local fixture | Groups | Parent differences | Rebuilt differences |
| --- | ---: | ---: | ---: |
| `fetch_lifecycle` | 14 | 12 | 0 |
| `fetch_edges` | 12 | 9 | 0 |
| `fetch_transport` | 8 | 7 | 0 |
| `style_scroll` | 11 | 9 | 0 |

- Verified dynamic document text after a local POST in Markdown and both semantic outputs. A script-created null body remains absent; the reference browser's HEAD and 204 network responses expose empty readable streams. The HEAD transfer must not wait for the declared length. A service worker that falls back to the network must not consume the upload twice.
- Minimal Rust library tests passed 50/50. The previous SDK example expected 50px of displacement beyond the scroll limit. With its original inline button the reference measured 82px of content vs. 80px in Core, both in a 40px scrollport. The updated SDK fixture (`8210d038`) checks clamping and hit testing at each actual maximum. The separate block-button control measures 80/40 with 40px displacement in both. The 2px inline line-box difference is still open; it is outside the four fixture counts.
- Ran 64 focused Zig filters (208 passing invocations), CLI result classifications and a minimal SDK driver with 100 navigations. A separate parent comparison covered 34 Element files and four request/message groups. The header assertions now follow sorted and combined iteration, independently measured in both browser sessions. The larger position, message-event, Fetch and XHR groups remain non-green in both revisions. No full-suite claim.
- Prior public checks were not concurrent. The ordinary profile displayed a package document, whereas an earlier clean profile and an older Core received refusals. Neither a shared public egress address nor a causal browser difference is established. No new public site requests or browser state imports in this checkpoint.

| ReleaseSmall | CLI | Library (alternative) | SDK launch P95 | Single-page peak RSS median | 100-page peak RSS |
| --- | ---: | ---: | ---: | ---: | ---: |
| Parent | 70,886,952 B | 78,845,984 B | 44.26 ms | 41.02 MiB | 42.23 MiB |
| Rebuilt | 70,888,056 B | 78,847,696 B | 44.45 ms | 41.09 MiB | 42.59 MiB |

20 alternating fresh launches, five single-page processes and one 100-navigation process per build. The measurements are local observations, not a throughput guarantee. No new runtime, dependency or asset was added to the Core profile.

## Servo migration baseline — ebf652542

On Darwin arm64, the existing cached Core binaries matched the last recorded byte counts (70,888,056 CLI, 78,847,696 library). The offline minimal Rust SDK passed 50/50 tests and the loopback browser_environment driver passed --environment --stress with the matching CLI, 100 navigations and a 46,104,576 B maximum RSS. This is a cached-binary check, not a new Zig build. The preceding release measurements and unresolved position, message, Fetch and XHR results remain historical, not a green full suite.

The [public inventory](SDK_BASELINE.md) indexes all-feature rustdoc and 85 direct ABI call relationships. Run labs/servo-headless/tools/restore.sh from the repo for an independent source recovery (no checkout overwrite). The first run matched 1,315 tracked files including modes, aggregate SHA-256 0494c95de2596530ec3357614d765a0a0f70c9c043df3416b644e9e8a4b514e3. Run tools/inventory.py with that source root and the all-feature rustdoc doc/wisp directory as arguments.

## Servo 0.9.0 standalone acceptance

The [isolated lab](../labs/servo-headless/) passed on macOS arm64 with display variables absent. Release binary 128,316,960 bytes; first frame plus load 158 ms, 1,000 navigations and two WebViews; time -l: 1.38 s real, 1.26 s user, 0.66 s system, 245,481,472 B max RSS. The GL driver warned about a texture; correctness was checked by DOM and event assertions, not rendering. No Linux claim. The raw Promise result was an empty object. Explicit settlement passed delayed resolution, rejection, timeout and recovery tests. The initial build encountered a Rust raw-string delimiter error and a stale dependency invocation; corrected before these runs.

## Servo workspace and owner runtime

Moved the validated host into wisp-servo. The root workspace excludes the old Zig and SDK workspaces. The runtime owns all WebViews on one thread; bounded commands and individual reply channels carry page IDs and deadlines. The release queue_lifecycle test passed active-owner exclusion, cancellation of a pending evaluation, timeout recovery and stale page rejection. This is cooperative cancellation, not a hard kill of arbitrary script code.

## SDK and document extraction

The workspace release tests passed the public API loopback flow and owner queue tests. Assertions cover automatic waiting, generic evaluation, visibility filtering, Markdown, role and geometry output, DOM state, trusted input, same-origin Fetch with a cookie and a real 201 response, origin storage, async page operations, explicit close and last-handle release. DOM content is distinct from main-document HTTP metadata. Legacy protocol mode, response interception and status parity are not asserted.

## Compatibility path

The old path now re-exports the Servo SDK and disables native build scripts. Its standalone offline library test opened about:blank and resolved a Promise, and the previously tracked basic example compiled unchanged (unused mut warning). No third-party URL was loaded. Async integration also passed awaitable input, cancellation, document extraction and invalid viewport handling. Old feature flags and the full 0.1 API remain incompatible.

The consolidated offline check (labs/servo-headless/tools/verify.sh 1000) passed formatting, Clippy, four workspace cases, the compatibility-path test and the standalone lab. The workspace probe measured 128,358,176 B, 190 ms first frame plus load, 236,830,720 B maximum RSS (Darwin time -l), 3.35 s elapsed, 3.52 s user, 1.32 s system. The driver warning persisted. These are individual runs, not cold-start percentiles or measurements of an idle background process.

## Structured semantic tree

Document nodes now use parent indices in preorder. The public loopback test checks main → heading/link edges, actionable descendants and a JSON round trip. The full offline verification passed again (five tests including the old path; 1,000 navigations; 128,358,176 B executable; 170 ms to first frame plus load; 244,629,504 B maximum RSS; 1.64 s elapsed, 1.70 s user, 0.91 s system). The graphics warning is unchanged.

## Navigation observations and back-forward cache

On macOS arm64, the loopback redirect → document, explicit 429 Fetch and 403 navigation ran once per path. Native phase Complete was distinct from HTTP Unknown; the explicit Fetch returned RateLimited. The initial test build had a moved fixture log handle (E0382); corrected to inspect the retained Arc. Four release lab runs of 1,000 navigations in order: retain, clear every 25, clear every 25, retain. Final history counts: 1,001, 1, 1, 1,001. Peak RSS in bytes: 233,078,784; 327,401,472; 320,552,960; 233,275,392. The clearing runs used more peak memory and took longer in this sample. Leave automatic clearing off.

## Input target stability and named keys

One runtime command now resolves the original locator on each readiness check. The synthetic fixture replaces a disabled button with two controls and verifies that only the intended control receives a trusted click. It also exercises Enter and rejection of an unknown key. The consolidated macOS release check passed 7 workspace tests plus the compatibility-path test, formatting, Clippy and 1,000 navigations. The 128,363,056 B probe reported 165 ms through first frame and load, 238,092,288 B peak RSS, 1.54 s real / 1.59 s user / 0.91 s system. The existing GL warning persists.

## Linux ARM64 headless validation — e51568f97

Built the tracked workspace and lab only in a disposable Debian 12 ARM64 container (Rust 1.99.1, opt-level 1, 64 codegen units, three build jobs). No display variables, virtual display, GPU device node or host browser. Four tests and 1,000 local navigations passed, including input, Promise recovery, multi-page storage and shutdown. The release lab was 153,086,936 B. First frame plus load 62 ms, peak RSS 406,408 KiB, 2.44 s elapsed, 2.78 s user, 0.32 s system. Graphics startup reported missing XDG_RUNTIME_DIR. The offline verification script now uses a private temporary runtime directory, but that update and later SDK revisions have not been retested on Linux. This is not x86_64 evidence. The container was removed after exit.

## Process lifetime and terminal errors

Servo 0.9.0 initializes global options once; the JS runtime cannot be initialized after shutdown. The host guards this boundary. Runtime tests distinguish a concurrent owner (Busy) from a post-teardown launch (Closed). A separate test injects the terminal Servo delegate notification, not a live process crash. The consolidated macOS release run passed eight workspace tests and one old-path test with a private temporary runtime directory. The 128,364,352 B lab ran 1,000 navigations, first load plus frame 207 ms, maximum RSS 240,910,336 B, time 1.49 s real, 1.36 s user, 0.78 s system. The macOS graphics warning persists.

## Document response integration

The workspace patch is based on the verified 0.9.0 servo-net-traits package (see the vendor README). The upstream delta audit identified two Rust insertions and a manifest change; all other included library files were byte-identical. The first overlapping dependency build saw an incomplete Nav type (E0560); subsequent builds use the complete type. A slot test exposed a fragment delimiter mismatch in BeforeFragment; the corrected key uses AfterQuery and passed the same test without weakening its assertion.

The navigation test verifies final response status after a redirect, a 403 with nonempty text, 200 with a synthetic challenge marker, 429, 404, 503, 201, hidden content and a 403 child frame. It counts each loopback target exactly once. A secondary Fetch and a separate WebView must not replace the current page's status. Two queued navigations return distinct outcomes even when the later future is awaited first. An external path consumer without the patch returned Unverified on a synthetic denial rather than claiming success.

## Cross-platform response contract

Both ARM64 systems passed the same nine workspace tests and 1,000 synthetic navigations with no display variables. The Linux build started with the earlier fragment comparison; the corrected file was supplied before wisp-navigation compiled. The 42 inputs were checksum-matched to the corrected staging tree ccabce1e2d132fd5c4b495d878b7a68920bf72c3; later changes were documentation and an offline source-audit helper only. No display service or GPU device was provided. The Linux private 0700 runtime directory eliminated the earlier XDG diagnostic; the ephemeral container was removed. The macOS GL diagnostic persists.

| Release probe | Executable B | Frame + load ms | Time real/user/system s | Peak RSS |
| --- | ---: | ---: | --- | ---: |
| macOS arm64 | 128,515,360 | 217 | 1.60 / 1.55 / 0.88 | 240,533,504 B |
| Debian 12 arm64 | 153,071,872 | 56 | 1.85 / 2.07 / 0.28 | 394,052 KiB |

These are single workload observations, not throughput comparisons: Linux used release opt-level 1 with 64 codegen units. macOS also passed fmt, Clippy with warnings denied, a separate legacy path test and the unmodified basic example compilation. A downstream test initially passed a Page instead of a Browser to the README example (E0308). The corrected consumer verified both the documented Browser call and a URL fragment. An unpatched consumer returned Unverified on the same-origin denial fixture.

## Servo-only migration acceptance — e92246098

The updated ARM64 workspace passed all nine tests on both macOS and Debian Linux with no display variables. The macOS verification also checked the standalone legacy import path, compiled its original basic example, and passed formatting and Clippy. The Linux container had no GPU device and used an isolated 0700 runtime directory; the earlier XDG diagnostic did not recur. The fragment fix was synchronized before its crate compiled; all 42 Linux build inputs were checksum-matched against the corrected index. Only documentation and the independent source audit tool changed between that index and the commit.

| Final release lab | Bytes | Frame + load | Peak RSS | Real / user / system |
| --- | ---: | ---: | ---: | --- |
| macOS ARM64 | 128,515,360 | 217 ms | 240,533,504 B | 1.60 / 1.55 / 0.88 s |
| Debian ARM64 | 153,071,872 | 56 ms | 394,052 KiB | 1.85 / 2.07 / 0.28 s |

Both lab runs completed 1,000 navigations with unique document checks, trusted input, Promise error recovery, shared and per-view state, and shutdown. Linux used release optimization level 1 and 64 codegen units, so do not infer relative speeds. The macOS GL texture warning remains. Two downstream workspace tests passed with and without the network patch. The first README harness mistakenly passed a Page instead of a Browser; corrected the caller and ran the documented function and a fragment URL. The old-path smoke covers supported source idioms, not every retired protocol or ABI.

Recovery was independently repeated for the 1,315-file baseline; both aggregate hashes match the frozen checkpoint. The regenerated SDK index matches the committed inventory. The first audit aggregation incorrectly counted prior test lines printed in a mixed recovery transcript; the direct recovery file and actual test runs were checked separately.

## 2026-12-16 — initial document comparison with Servo GUI

Baseline a2f07029f. A disposable loopback test served the same HTML bytes to the parent, the new embedded build, and stock Servo 0.9.0-d3c09dcb1 in windowed and headless modes. Independent fresh profiles reported 11 observations. The parent had two history entries instead of one, lacked SHA-256 digest and Brotli streams, and a temporary evaluation property was intermittently present during a later module task, not at page start. Both stock modes and the final SDK agreed on all 11 local observations. Local first requests matched on method, protocol, field names and selected content negotiation, origin and referrer checks. No live request values or session data were collected.

The new initial_document integration test checks a SHA-256 known answer, Brotli round trip, first and subsequent history, synchronous global writes, Promise waits, explicit blank access and repeated fresh pages. Initial failures exposed an async result still present after timeout and premature removal of a page on cancellation during blank creation. Both were corrected. An earlier lint run flagged a nested condition. The consolidated macOS release check then passed formatting, Clippy, 10 workspace tests, the legacy-path test and 1,000 navigations. The cancellation test passed three additional times. The previous macOS GL warning remains.

A single separately authorized public read of the requested package page on the feature/initial-navigation candidate received HTTP 403 with a challenge marker. No package content was accepted. The isolated harness allowed one destination and rejected one secondary tunnel. No retry, challenge interaction or browser state import. The later timeout cleanup and cancellation fixes were retested on the loopback suite only. Stock shell public behavior in the user's existing session and public egress equality were not independently verified.

## Single-snapshot package reads

The previous measurement path checked a page predicate, then separately read a snapshot and classified the document. That was a potential inconsistency on a successful dynamic page, not the reason for the earlier public 403, which terminated before these reads. The new open_document operation waits for all requested text in the same visible snapshot, retains the original navigation identity and withholds content on refusal.

The loopback document_read integration accepted a delayed package description with a version, install command and README, even when another navigation was queued and awaited first. Hidden or nonconcurrent markers did not pass. Main-frame refusal, marked 200 and 403 challenges, and rate limiting returned no document. A failed secondary image did not replace the 200 main-frame outcome. Each named fixture was requested once. The final macOS offline check passed formatting, Clippy, eleven workspace tests, the old-path smoke test and 1,000 lab navigations. No additional public request was made. Public package retrieval remains unverified.

## 2026-12-16 — simultaneous isolated shell and SDK diagnostics

At 17a560d4c, the windowed reference and a Release SDK reader were started 1.306 ms apart, each with a separate empty profile, one navigation to the same requested public package URL and the same restricted destination policy and upstream proxy configuration. Both established a tunnel. The SDK received one main response, with HTTP 403 and a challenge marker, no redirect and no document payload. Open through classification took 876.896 ms; worker wall time 902.881 ms; peak RSS 102,154,240 B. There was no interaction with the verification page or retry.

The GUI process was running but its independent window was not available through accessibility. The operator subsequently confirmed that the GUI displayed the package page. The initial HTTP status, timing of the visible content and number of document transitions were not independently captured. One other connection was blocked for the SDK and 27 for the longer-lived GUI. These are connection counts, not a count of unique resources. They cannot establish a matching network path, a successful GUI navigation or the cause of refusal. A newly initialized profile under a single-destination policy is not equivalent to an existing desktop session.

Separate loopback controls with the same binary produced NetworkError and no status on local CONNECT rejection, AccessDenied on ordinary 403, Challenge on explicitly marked 403, and Content on a valid 200 with one failed secondary image. These controls separate transport and application outcomes but do not demonstrate public acceptance. Do not infer an SDK environment defect from this comparison or run a new public attempt without a separately agreed test window.

## 2026-12-16 — page-initiated replacement during a text wait

The prior user-observed GUI success is distinct from the SDK's observed first-document refusal. Worker lifetime was about 0.90 seconds; the GUI was left open for roughly 45 seconds. This does not establish its time to content.

On isolated loopback pages, the stock windowed shell reported rendered fixture text via a DOM and geometry check. The same SDK reader as the previous comparison succeeded with 1.8 s of ordinary delayed content on a single 200 response but returned Unverified during a same-URL replacement initiated by an accepted document. An early request event had invalidated the previous response before the new load completed. The corrected reader obtained the complete fixture in both cases. It observed one request for the delayed document and two for the page-directed replacement, matching the GUI. No SDK navigation retry was added.

A regression on consecutive reads first produced Unverified instead of Challenge. Waiting only for request counts then timed out. The final fix isolates a pending view only on a subsequent explicit navigation after an interrupted read. Three targeted passes were followed by the consolidated macOS release check: formatting, Clippy, 12 workspace tests, the compatibility-path test, and 1,000 synthetic navigations. Refused replacements produced no payload. No additional public page was loaded. The 2xx control cannot explain the public 403 or establish public SDK success.

## 2026-12-17 — opt-in loopback profile
The profile fixture exercises the first inline script, main and Fetch headers, repeated processes and child pages. The media fixture confirms stable seeded 2D and audio readbacks, but no native WebGL. One unprofiled replacement test process exited with SIGSEGV during the media checkpoint; three isolated runs and a complete offline rerun passed. Cause unconfirmed.

## 2026-12-17 — shared business SDK

The loopback integration exercises typed and dynamic row extraction, scoped form input, same-origin iframe and open shadow tree, version-bound snapshots, HTTP verbs, session stores, process isolation, ordered batch outcomes and cross-page scheduling. An iframe exposed a gap between a completed native load and document readiness. The new typed read waits for readyState inside its existing deadline, without changing the immediate legacy classification. The skill's Rust block is compiled by the workspace doctests.

## 2026-12-17 — loopback catalog contracts

The catalog example exercises six synthetic desktop/mobile profiles with both SDK modes. Each case uses a fresh process and an ephemeral local origin. The test compares the first script's document observations to the requested values and checks the request headers on the main document, stock and quote. Both service routes require the session created by the page's search button; negative controls expect HTTP 401 before interaction. This tests the embedded engine, not separate operating systems or native Safari. See the [SDK skill](../.agents/skills/wisp/SKILL.md#可运行的商品查询示例) for the canonical commands.

The twelve CLI combinations and the example matrix passed locally. The first workspace run saw an unrelated, pre-existing untracked test report Unverified instead of Content. Both workspace reruns passed, including the skill doctest. No engine code changed.

## 2026-12-17 — SDK-owned catalog presets

The catalog uses the public SDK for platform selection without a local loader. Compatibility tests compare each constructor to the former JSON fixture and exercise partial, grouped, ordered and nested updates. The loopback matrix also checks regional settings, viewport overrides, rejection of conflicting languages and inheritance across pages for both sync and async launch. See the [project skill](../.agents/skills/wisp/SKILL.md#回环兼容性档案) for the canonical usage.

Local offline verification: 37 workspace tests passed, including both skill doctests. The catalog verified all 12 preset/mode combinations plus two override cases. Formatting and the strict workspace Clippy check also passed.

## 2026-12-17 — cooperative page scheduling and performance gate

Darwin arm64, Servo 0.9.0 unchanged. The local fixed-workload driver was built and measured before runtime edits. Cached assets, delayed text and page counts were checked separately. Compact alternating wall/CPU medians in ms and process peak RSS in MiB (4 pairs except 64 pages: 3 pairs):

| workload | wall before → after | CPU before → after | RSS before → after |
|---|---:|---:|---:|
| cold | 89.33 → 71.98 | 93.21 → 74.82 | 67.42 → 62.89 |
| 15k elements, 450 ms delayed text | 828.78 → 667.95 | 689.32 → 410.11 | 208.91 → 160.40 |
| 10 action lists | 940.05 → 445.72 | 1036.13 → 542.91 | 212.69 → 156.70 |
| 100 create/open/close | 3047.98 → 666.12 | 3375.47 → 955.48 | 119.53 → 68.64 |
| 10 independent pages | 1989.34 → 346.90 | 720.32 → 406.00 | 105.09 → 133.33 |
| 32 independent pages | 6310.15 → 786.67 | 2292.94 → 1071.12 | 253.18 → 276.92 |
| 64 independent pages | 13061.31 → 1556.28 | 4727.97 → 2149.41 | 478.81 → 521.33 |

Per-page server delay 80 ms plus 60 ms of asynchronous hydration in batch cases. At 32/64 pages throughput reached 41.36/41.56 pages/s with rising peak memory and connection pressure. Fixed 750 ms DOM wait increased wall 1.8%, 2 s Promise increased 0.4%; both used less CPU. Same-page 100-navigation peak RSS rose 5.1%. Compact driver changed from 90,601,840 to 90,708,256 bytes. Fast and application PGO produced 96,669,376 and 96,702,704 bytes. Held-out 32/64-page PGO wall deltas against fast were -0.6%/+0.4%; keep the original defaults.

The active workspace passed 40 tests, the isolated staged Cargo tree passed 31, and the legacy SDK test passed from its original standalone manifest. Running that latter manifest under a nested archive hit workspace discovery rather than a product failure. No public-site workload was run. These are local measurements with the existing worktree changes included, not production SLAs. See the headless lab for reproduction.
