# Browser decisions

**Current policy:** Servo is the only maintained engine. New SDK work belongs in
[crates/wisp](../crates/wisp). The [migration decision](#servo-migration--supersedes-the-v8-retention-decision)
supersedes the earlier engine and ABI decisions.

## Historical engine decisions (superseded)

- Use Zig and Rust for product code. HTML and JavaScript in tests exercise web content; they are not a second automation runtime.
- Keep the V8 backend and existing C ABI. Full is the default build. Core omits document export, not the byte decoder or Canvas path painting. The two profiles have independent installation prefixes.
- Ordinary navigation is resource-capable by default. Protocol mode and explicit masks remain constrained. Skipped network images must not report successful downloads.
- A replacement iframe inherits its predecessor's outstanding parent load slot. Ignore obsolete initial tasks by loader ID. A queued load event is distinct from the ready-state transition.
- Check message destinations at delivery. Initial blank documents inherit their creator's origin except where sandbox isolation applies. An opaque origin's public serialization is not an identity.
- Local storage is origin-scoped. Session storage adds the top-level frame ID; opener copies are independent and reloads keep the tab identity.
- Do not infer geometry from site names or CSS class strings. Report initial intersections and threshold changes. Background APIs are limited to the documented session-based scope; do not report persistence across browser sessions.
- Stream clones use a shared reader and separate branches. Locked or already consumed bodies fail instead of returning empty data.

### 2026-12-16

- Reuse native Rust layout and font libraries rather than adding a GUI or image-based geometry lookup. Cache only numeric results in Zig and drop all transient tree state after a layout pass.
- Keep registrations and cache entries in the current session only. Use a separate worker context, validate origin, script MIME and scope, and reject unsupported registration types. No persistent agent process.
- Distinguish access outcomes, network errors and render failures from empty and readable documents in both JSON and the SDK. Require content checks on the caller side.

- Use a visible browser as a reference for synthetic documents, not as a production dependency. Compare content and style values on identical bytes; never infer a browser deficiency solely from an HTTP refusal. Keep style references and parser fixtures local to the test suite.

### Browser reference and implementation boundaries

- Apply the [Fetch Standard](https://fetch.spec.whatwg.org/#dom-request) and test browser behavior with local documents. Compare request ownership in [Blink](https://github.com/chromium/chromium/blob/main/third_party/blink/renderer/core/fetch/request.cc), [Servo](https://github.com/servo/servo/blob/main/components/script/dom/fetch/request.rs), [workerd](https://github.com/cloudflare/workerd/blob/main/src/workerd/api/http.c%2B%2B) and [Miniflare](https://github.com/cloudflare/workers-sdk/blob/main/packages/miniflare/src/http/request.ts). Worker runtimes are implementation references, not substitutes for a browser. Reuse the existing Zig streams and native HTTP client; do not add runtime dependencies.
- Keep ordinary response content separate from [explicit challenge outcomes](https://developers.cloudflare.com/cloudflare-challenges/challenge-types/challenge-pages/detect-response/). Do not transfer a user's browser state. Equal local DOM behavior does not explain a refusal at a remote service.
- [CSSOM View](https://drafts.csswg.org/cssom-view/#scroll-a-target-into-view) governs alignment. Treat [clipped overflow](https://drafts.csswg.org/css-overflow-3/#valdef-overflow-clip) separately from hidden scrollable content. Do not infer scrollability from class names.

## Servo migration — supersedes the V8 retention decision

Freeze the previous engine at ebf652542. Only Servo 0.9.0 will back the new Rust SDK. No second backend, compatibility C ABI development, automatic fallback, window or screenshot API. Keep software layout for geometry and hit testing. Assert outcomes from DOM, trusted input events and network observations, never pixels. The legacy engine is archived and receives no further maintenance. See [baseline inventory](SDK_BASELINE.md).

## Native response observation

Load completion cannot establish status. A second Fetch would duplicate navigation side effects and can use a different cache or credentials. Instead, pin the upstream Servo 0.9.0 network traits and add two observation points: top-level request creation and the existing response callback. The workspace patch preserves the original transport and forwarding paths. Wisp stores only one bounded observation per live view; no raw headers or payloads. Unpatched consumers receive an explicit unverified result. Full header access is not a supported capability.

The fragment separator is not part of a request identity. The url crate's BeforeFragment position includes the separator. Use AfterQuery and test both distinct query strings and fragment-only changes when revisiting the bridge.

## Native page parity

Use the version-matched Servo shell as a reference on isolated local documents. Enable the upstream SubtleCrypto and Brotli stream features rather than injecting stand-ins. Do not create a synthetic history entry for a fresh network navigation. Keep condition evaluation synchronous unless the expression actually suspends; do not force a Promise for every wait poll. Preserve the ordinary blank document for pre-navigation scripting. A cancelled first read drops its provisional WebView, not the page handle.

The main HTTP result precedes evaluation of returned page scripts. Matching a set of local DOM properties cannot explain why a remote server treated two sessions differently. Never claim public acceptance without checking actual document content.

## 2026-12-17 — Opt-in size profile

Use `cargo build --locked --profile compact -p wisp-servo-headless` for
a small standalone build. The executable is under `target/compact/` unless
the target directory is overridden. Keep `release` for symbolized diagnostics.
The compact profile uses size optimization, ThinLTO, one codegen unit and
symbol stripping. It changes neither Cargo features nor panic behavior.
Stripped backtraces have less detail, and linking multiple test binaries can
be slow. Validate with `cargo test --locked --profile compact --workspace --tests`.

Compare final executables for the same target and sources, not intermediate
Rust archives. A downstream application must select the profile in its own
workspace root; dependency manifests cannot set the final link profile.

## SDK consistency

The project skill is the single application-facing usage specification; its Rust examples are doctested. Preserve existing SDK entrypoints, use shared typed operations and explicit result classification, and keep browser Fetch in the page realm. The opt-in compatibility profile is for loopback fixtures only; no identity overrides on ordinary pages. Offline builds without WebGL must report the missing native API rather than synthesize a context.

## Built-in compatibility profiles

The six synthetic catalog presets are typed constructors in wisp-core, not runtime files. Frozen JSON inputs under the core tests protect the original wire format. Individual setters change only their target; grouped and nested overrides preserve siblings. Cross-field checks remain at engine initialization. Explicit preset name parsing and JSON deserialization are distinct, so old partial profiles are never expanded. Browser startup, one-owner inheritance and loopback-only enforcement are unchanged.

## Performance work

Keep the engine, features, viewport and network policy identical for paired measurements. Never pool live WebViews to save startup cost or infer an unchanged snapshot from URL equality. A frame notification is not a reliable proof of all style and DOM changes; do not cache complete snapshots across independent SDK calls. Prefer typed in-process ownership, projection and observer-assisted waiting. Compare fast/PGO as opt-in experiments; retain existing defaults unless measurements justify changing them.

## 2026-12-17 — Document projection cost

Keep snapshot traversal local to each call. Read display once per visited
element, resolve visibility only for local output, and walk siblings without
materializing a child list. Hidden parents may contain visible descendants.
In action-only projections, preserve the semantic prefix through the last
possible control for full-document parent indices. Retain label descendants
and explicit roles. Do not change the navigation or document readiness rules.

Do not treat a fast in-page Fetch as a network round trip without an origin
counter. A cacheable loopback response served all four operations with one
origin GET; no-store required four. Also keep same-page navigation failures
in performance results: in 12 paired 100-navigation runs, each build had
two Unverified runs. Do not accept missing main-response evidence as success.

## 2026-12-18 — Owner scheduling and independent readers

Load completion and URL history can arrive on separate channels. Synchronize
with the history notification only when evidence does not yet match; never
invent a status, reuse a previous response, or replay a navigation. A missing
match stays unverified. Each active page owns a notification bit and a timer;
cancellation, paint and callback completion must make progress independently.
Reuse only uniquely owned matching retired surfaces, never live documents.
Bound the cache at two surfaces of at most 2,097,152 pixels each.

Use compact sequences for node and rectangle fields inside the typed snapshot
bridge, preserving field order and public object serialization. Keep worker
stores independent, with one fresh page per item and no implicit retries.
Use process pools only for independent jobs, not as a transparent replacement
for shared storage, or as a substitute for process sandboxing.

## Idle resource retirement and measurements

Keep the two-surface cap and exact-size exclusive reuse. Drop retired
surfaces on the owner thread after 120 ms even if a different page is active.
Drive one teardown turn and arm a deadline only for retained surfaces.
Do not trigger process-wide heap reclamation: the default-zone relief hint
returned zero bytes in all four instrumented trials. Do not flush HTTP caches,
trim session history, or change JS collection policy to hit an RSS target.

Coalesce already pending frame wakeups without changing drawing cadence,
animation callbacks or input flushes. Measure retained RSS with the engine
alive, not via process termination. Trace surface counters are counts, not
bytes; cached_surfaces is a high-water mark, retired_surfaces_now a gauge.

## Pipeline-local raster and renderer ownership

Use pinned, checksum-verified Servo overlays, not registry edits or an engine fork.
Only completed same-origin responses without explicit CORS settings and with a
safe result may use a pipeline's bounded directory. Compare complete encoded
bytes. Limit entries to 64, each at most 128 KiB, with a total capacity budget
of 1 MiB. Hold decoded data weakly. Large static RGBA buffers can share a
registration, not a URL, a load event or mutable animation state. Final eviction
deletes a shared key exactly once. Do not assume all image URLs carry different
bytes when evaluating peak RSS. Preserve independent keys for animated content,
SVG rasterizations and canvas. Reclaim only free WebRender frame chunks.

Reject unconditional immediate uploads on Apple Silicon. In five alternating
three-view, 24-distinct-image pairs that experiment reached 917.23 MiB peak
RSS versus 682.55 MiB on the original baseline. Stop that trial and retain
the native upload method. Share only WebRender's worker pool and recycled
allocation chunks across overlapping renderers on an owner, never GL keys
across pipelines or browser stores.

## Full-resolution opaque images

For eligible static RGB8 images, store all RGB samples at their native dimensions.
Discard only the redundant constant 255 channel, not pixels. Consecutive
byte-identical scanlines can reuse the preceding row's offset. Keep metadata,
logical length, display-list references and the per-pipeline identity map
independent of RGBA materialization. Keep the raw path for animations,
nonopaque data and ineligible dimensions. Explicit IPC still sends ordinary
pixel data. Canvas snapshots may borrow a materialized plane or expand a
temporary one; borrowed frame slices retain valid data for their entire lifetime.

In-process painting uses WebRender external buffers, never external GPU
textures. A renderer owns its scratch buffer, which is reused across image
locks and released if larger than 4 MiB. Cancelled transactions are not
acknowledgments: retire the unique external ID after FrameTexturesUpdated,
or when that renderer is destroyed. Do not change filtering, mipmaps, tiling,
resolution, resource loading or the PBO upload policy.
