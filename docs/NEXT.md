# Remaining Servo validation

1. Repeat the locked workspace tests and 1,000-navigation probe on Linux x86_64 without DISPLAY, WAYLAND_DISPLAY, Xvfb or hardware acceleration. Linux ARM64 passed on e51568f97; rerun newer lifecycle and navigation tests on Linux and check the private runtime directory eliminates the prior XDG diagnostic.
2. Profile longer runs and successive page batches on one owner. Restart after teardown is intentionally rejected. Measure idle CPU, retained memory, threads and file descriptors. Do not treat a successful 1,000-page run as leak detection.
3. Compare the [frozen public inventory](SDK_BASELINE.md) with downstream usage before claiming compatibility. Verify redirect and main-response metadata using actual Servo events, not a second Fetch. Keep HTTP outcomes distinct from DOM state.
4. Extend input and semantic cases to shadow roots, nested frames, complex text and occlusion. Replacement of a disabled target now has a regression test. Do not use rendering output as acceptance evidence.
5. Old Zig build automation is outside the Cargo workspace. Retire legacy packaging jobs separately before publishing. Do not add a second engine or a screenshot feature.

See [security scope](SECURITY_SCOPE.md). Use local fixtures only.
