# Browser validation checkpoints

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
