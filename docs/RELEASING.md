# Publishing the Wisp Rust SDK

The [registry package](../README.md) is named **wisp-browser**. Its library
target is **wisp**. The separate **wisp-browser-derive** proc macro is pinned to
the exact SDK version and re-exported as `wisp::Extract`. Neither `wisp` nor
`wisp-core` on the registry is part of this release.

## README and examples

The English root README is the source for the GitHub homepage, the registry
README and crate-level Rust documentation. Keep its links absolute and its Rust
blocks compilable. Update [the Chinese edition](../README_CN.md) alongside it.
The package gate checks that the archive contains the complete root README.

## Packaging boundary

Cargo does not propagate dependency patches to an application's workspace.
The Rust [assembler](../tools/src/dist.rs) copies selected SDK sources, tests,
the pinned networking observer and four verified overlays into an isolated
distribution. It packages the engine manifests as inert templates, along with
a separate lockfile. No engine binary is shipped. The private static library
is built in release mode by [build.rs](../release/build.rs), even for debug
applications. A clean first build requires access to uncached dependencies
and the native Servo build prerequisites. Offline builds require both graphs
to be cached. A shared CI cache, if used, must not be the outer Cargo build
directory. The default uses only Cargo's OUT_DIR.

The distribution uses a private byte-oriented interface between two Rust
dependency graphs in the same process. It transports commands, wakeups and
typed responses, not Rust layouts. This adds serialization overhead relative
to the direct workspace runtime; repository benchmarks are not registry
performance claims. The engine uses the application's allocator rather than
installing a second global allocator. The resource registry is initialized
before Servo starts. Recheck both details on every Servo or inventory upgrade.

## Release gate

Use a clean main checkout with stable Rust, a direct crates.io index and no
pre-existing dist directory. Update the workspace version, native link key
and ABI symbol prefix together for incompatible ABI changes. Run the
[workspace gate](../CONTRIBUTING.md), then:

~~~sh
cargo fetch --locked
release/verify.sh
~~~

The gate builds both packages, runs SDK tests against the distribution,
packages both archives and checks an independent consumer with only those
archives and their ordinary registry dependencies. The smoke test uses
loopback and checks HTTP 200 and 404, document reads, derived extraction
and JavaScript evaluation. The preview source is command-local and never
changes user Cargo configuration. Keep generated sources, archives, local
credentials and benchmark results outside Git.

## Upload

Only after verification, use the manual **Registry integration** workflow
on main with **publish** enabled and a scoped crates.io token configured
as a repository secret, or publish locally from the same clean revision:

~~~sh
cargo publish --registry crates-io --locked --manifest-path dist/Cargo.toml --workspace
~~~

Ordinary pushes and PRs never publish. The derive must be indexed before
the SDK. If interrupted after the first upload, check its registry hash
before resuming with only the missing package. Versions are immutable.
Confirm both published checksums, install with `cargo add wisp-browser` in a
fresh application, run [the smoke test](../release/smoke.rs), then tag the
tested commit and create the GitHub release. A failed verification or
missing credential is not a published version.
