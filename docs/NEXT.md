# Remaining Servo validation

**Priority: memory after closing image-heavy pages.** Reproduce the
[three-page apparel case](IMAGE_BENCHMARK.md) across repeated batches.
Track live raster planes, renderer keys and allocator retention separately
at zero pages and after 2 and 10 seconds. Compare against the baseline
with identical images, source dimensions and concurrency. Check close
replies separately from the page count.

1. Repeat the locked workspace tests and 1,000-navigation probe on Linux x86_64 without DISPLAY, WAYLAND_DISPLAY, Xvfb or hardware acceleration. The patched ARM64 Linux build passed with a private runtime directory and no XDG diagnostic; x86_64 has not been exercised.
2. Profile longer runs and successive page batches on one owner. Restart after teardown is intentionally rejected. Measure idle CPU, retained memory, threads and file descriptors. Do not treat a successful 1,000-page run as leak detection.
3. Compare the [frozen public inventory](SDK_BASELINE.md) with downstream usage before claiming compatibility. Extend the passing redirect and origin-status tests to cache revalidation, interrupted transfers and same-document history changes. Keep HTTP outcomes distinct from DOM state.
4. Extend input and semantic cases to shadow roots, nested frames, complex text and occlusion. Replacement of a disabled target now has a regression test. Do not use rendering output as acceptance evidence.
5. Old Zig build automation is outside the Cargo workspace. Retire legacy packaging jobs separately before publishing. Do not add a second engine or a screenshot feature.

See [security scope](SECURITY_SCOPE.md). Use local fixtures only.

6. Verify the new initial-document test and optional native feature dependencies on Linux before extending platform claims. The latest local GUI parity test is a macOS observation, not proof of public site acceptance. No automatic retries on a refusal.

- Verify native WebGL and its debug extension only after the optional Servo WebGL dependency is available in the offline build cache. Do not substitute a mock GL context.
- Investigate the intermittent native test-process SIGSEGV during the unprofiled replacement fixture if reproduced. Keep the original failure record.
