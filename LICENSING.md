# Licensing and attribution

Wisp uses the [GNU Affero General Public License v3.0 only](LICENSE).
Third-party components retain their own licenses and copyright notices.

## Servo

The Servo Project Developers provide the browser engine. The local
[network traits](vendor/servo-net-traits/README.md) and the [kernel patches](vendor/kernel/README.md)
identify upstream releases, modifications and source locations. The affected
Servo files retain their [MPL-2.0](https://mozilla.org/MPL/2.0/) notices.
See the Cargo manifests and lockfiles for the remaining dependencies.

## Historical source

Copyright (C) 2023-2026 Lightpanda (Selecy SAS)

Earlier revisions of Wisp were based on [Lightpanda Browser](https://github.com/lightpanda-io/browser),
including work by Francis Bouvier and Pierre Tachoire. The original sources and
their license headers are preserved in [repository history](https://github.com/0xleft99/wisp/tree/9b8fac136bd26616302e8c6c94ce932b9cad4b6d).
The former engine, native SDK and build tooling are no longer distributed in
the current source tree. Their historical notices are not a change to the
licenses of those revisions.

The registry distribution additionally includes selected MPL-2.0 Rust
sources from servo-allocator 0.9.0 (Servo Project Developers). Its release
patch removes the default global allocator declaration to avoid conflicting
with the embedding Rust application. Original file headers are retained.
