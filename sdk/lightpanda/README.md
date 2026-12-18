# Legacy Wisp Rust dependency path

Use [crates/wisp](../../crates/wisp/) for new projects. This path re-exports the current Servo-backed API via compat.rs. Its previous build script, native library, binaries and old test discovery are disabled. The previous basic example is compiled as an API compatibility check, not run against an external site.

No engine-selection flags are required. Do not pass the previous system, bundled or fingerprint feature flags. Old protocol sessions and C ABI functions are not forwarded. See the [frozen inventory](../../docs/SDK_BASELINE.md) for the pre-migration surface.

This standalone manifest selects the same network traits as the root workspace. For downstream Cargo workspaces, follow the [root patch instructions](../../README.md#main-document-http-status); Cargo ignores patches declared only in dependencies.
