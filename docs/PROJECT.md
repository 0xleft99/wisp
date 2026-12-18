# Wisp architecture: headless Servo

The root Cargo workspace is authoritative. It contains one browser engine, pinned to Servo 0.9.0. Use crates/wisp for all application code. The separate tools workspace can build before the engine overlays exist.

| Package | Responsibility |
| --- | --- |
| crates/wisp | Public Browser, Page, locator, snapshot, document session and async Task |
| crates/wisp-core | Configuration, errors, IDs, document, geometry and response types |
| crates/wisp-navigation | Request identity and a bounded document status slot per live WebView |
| crates/wisp-runtime | Single owner thread, bounded queue, reply channels, cancellation and page leases |
| crates/wisp-servo | Servo builder, software context, WebView delegate, input and JS callbacks |
| crates/wisp-derive | Derive typed extraction from field and selector annotations |
| crates/wisp-raster | Stream eligible PNGs and identify reusable immutable rasters |
| crates/wisp-plane | Store lossless RGB rows and manage renderer upload buffers |
| labs/servo-headless | Loopback-only acceptance driver calling the same Servo adapter |

## Registry distribution

Use `cargo add wisp-browser` and import `wisp::Browser`. The distribution embeds the same patched engine as a private static archive, built from source under an independent Cargo lock. The [release guide](RELEASING.md) describes the in-process interface, test gate and differences from a workspace build.

## Execution

One Servo instance and its WebViews live on the owner thread. The SDK exchanges owned requests and results. Engine wakeups and SDK notifications share a capacity-one wake channel. Commands on one page execute serially. While one page waits, other pages can progress on the same owner. Each queued job has a deadline; dropping pending work requests cooperative cancellation. A native hang is not interruptible by this mechanism. A timed-out navigation invalidates its page to avoid reusing a late completion.

Page IDs increase within the runtime. WebViews hold weak leases so closing the last live SDK handle releases the view. After shutdown the owner drops pages before Servo. The process can initialize Servo once. The adapter rejects a restart after teardown rather than entering Servo's one-shot options initialization or a previously shut down JS engine. The engine delegate treats backend disconnection as terminal and the worker drops outstanding reply senders.

## Document model

The software context supplies layout and hit testing without a window. No framebuffer is read back. Raw Promise results require explicit settlement before JSON conversion. The expression bridge executes in the page realm; it is not an isolation boundary. Scripts and extracted content are untrusted. Only a matching native response can establish the transport outcome. An HTTP error takes precedence over text in a rendered error page. The explicit Fetch API exposes its own response status only.

Markdown and role extraction inspect the main DOM and computed styles, not subframes or closed shadow trees. Hidden, disabled and offscreen are distinct: an offscreen element can be scrolled into view. Coordinates are CSS pixels, not proof of visibility on a physical display.

Document::children(None) yields semantic roots. Pass Some(index) to enumerate direct children. Document::actions() retains indices into the same full document. Use that method, not the convenience filtered list, when resolving parent references.

## Navigation evidence and history

Page::last_nav reads the native WebView URL, load phase and lifetime counts. Servo 0.9.0 passes the pending request to WebViewDelegate::load_web_resource, not the eventual network response. LoadStatus::Complete is a lifecycle event, not status 200. The local [servo-net-traits patch](../vendor/servo-net-traits/README.md) records the request UUID at document creation. The response callback attaches the status or network error and a challenge flag to that request before it forwards the original metadata. Events from other views, subresources or superseded request IDs cannot overwrite it. Only a per-process keyed hash of the target URL (including query but excluding fragment) is retained for correlation. A different committed URL, e.g. after a pushState path change, yields no match. The registration is removed when the tab drops.

Nav::status stays None when evidence is absent. HTTP(S) pages without metadata return Unverified, not Content. open_result holds the page through arrival and classification, even when another task is queued. Never issue a second HTTP transaction to reconstruct the first. Session::get returns the actual Fetch response status and has its own disposition().

Page::drain_events drains the latest 128 per-page load, history, URL-change and main-request events in delivery order and counts evictions. No bodies, URL strings, credentials or header values are stored in this queue. A redirect event means Servo marked the outgoing request as redirected. Explicit clear_history waits for history contraction; it is not storage or cookie erasure.

## Initial documents and JavaScript reads

A new page ID does not itself commit a document. The first open supplies the URL directly to WebViewBuilder; a first operation requiring a document instead creates an ordinary about:blank view. Subsequent opens reuse that view. The response registry serializes publication of the new WebView ID with the first network observation. Do not pump Servo events or wait for a response inside the registration closure. Startup measurements must include the first document if comparing against eager view construction.

SubtleCrypto and Brotli compression streams use Servo's native feature implementations. The bridge returns synchronous JSON results in the original evaluator callback; it does not define result properties on the page for ordinary synchronous reads or conditions. Suspended expressions still use a temporary slot in the page realm. A successful read consumes the slot in the same JS turn. Cancellation and timeout schedule cleanup; the slot is not a security boundary. No page-start polyfill or browser identity override is installed.

## Evaluation during a page-initiated navigation

A main request can precede the next load event, even when the URL stays the same.
The SDK checks pending requests, load phase and request/completion counts before
dispatching JavaScript and when collecting the result. A one-shot evaluation
that overlaps an observed replacement returns `ErrorKind::Navigate`. It is not
replayed. This also applies to `title()` and to suspended Promise reads.
Use `last_nav()` for a non-script observation, or `wait_title` / `wait_selector`
for a condition that should follow the replacement. Explicit wait predicates are
polled again after the new document settles under the original deadline; keep
them free of side effects.

## Single-operation document reads

`open_document(url, required)` uses the same navigation and response observer as `open_result`, then checks the visible text of successive document snapshots under a single deadline. Matching is by substring with whitespace normalization and ASCII case folding; it does not rewrite the returned text. The selected snapshot supplies the text, Markdown, semantic nodes and page identity together. Only `Content` carries a document. A response error takes priority over any text. A changed URL cannot satisfy the original read. When text was requested and a successful document initiates its own same-URL replacement, discard the old snapshot. Wait under the original deadline for both a new main-document request and a new completed 2xx load before collecting a fresh snapshot. The reader never starts that replacement. Unverified final responses, challenges, refusals and errors have no payload. If a read terminates during a still-pending replacement, a subsequent explicit open discards the unfinished view to prevent a late completion from crossing commands; this can reset that view’s history and session storage. The owner processes Servo events and other pages while waiting but never interleaves a second command on the same page. A timeout indicates missing content, not a new network attempt.

## 回环档案 / loopback compatibility profile

One immutable opt-in profile travels from the SDK builder to the owner's initialization command before Servo starts. All views on that owner inherit it; compare different profiles in separate processes. With no profile, no fixture preferences, geometry, scripts or headers are installed. The original no-override description above applies to this default path only. This is a visible, limited compatibility fixture, not a browser identity or a privacy guarantee.

| Input (camelCase) | Application and limits |
|---|---|
| userAgent | Native Servo Preferences.user_agent feeds both HTTP and Navigator. |
| language, languages, acceptLanguage | Native intl_locale_override supplies navigator.language and the default language header; explicit list uses the head hook, explicit weighted header uses the workspace network patch. First list entry must agree with language. |
| preset, uaFullVersion, platform | Chrome family derives four fixture client hints from the major/full versions, OS and Mobile token. No browser negotiation, GREASE or UAData emulation. Platform is also a document override. architecture is metadata only. |
| vendor, hardwareConcurrency, deviceMemory, maxTouchPoints, webdriver | HTML UserContentManager script supplies explicit document values (Chrome vendor default Google Inc.). Neither changes physical hardware nor hides instrumentation; see window.__wispFixture.unsupported. |
| connectionRtt, connectionDownlink | Document connection fields only; not network shaping. |
| locale, timezone | Defaults for Intl constructors; explicit caller options take precedence. Not Date, worker globals, native OS timezone, locale-sensitive prototype methods or the full ICU environment. |
| screen.width/height/availWidth/availHeight, viewport.outerWidth/outerHeight/screenX/screenY | Native WebViewDelegate screen_geometry with CSS-to-device conversion, default zero for unspecified geometry as in Servo. |
| viewport.width/height/deviceScaleFactor | Software surface size and native WebViewBuilder HiDPI, CSS clicks scaled to device pixels. Fractional device geometry is rounded. |
| webgl.vendor/renderer/unmaskedVendor/unmaskedRenderer, canvas.seed | Optional loopback readback only. WebGL getParameter uses existing native contexts and only exposes unmasked fields after the real debug extension is returned. No WebGL feature in this offline build. canvas.seed changes opaque pixels in 2D getImageData and returns a perturbed copy of AudioBuffer.getChannelData (not a live buffer); no changes to playback, toDataURL, toBlob, OffscreenCanvas, audio pipeline or workers. Unsupported prototypes appear in the fixture report. |

Servo 0.9 WebResourceLoad exposes observation or response interception, not a forwarding header setter. The workspace request builder supplies only the allowed fixture fields before native Fetch. The HTML head bind hook schedules UserScript before ordinary inline head scripts (verified by the first-script fixture); no guarantee for workers, non-HTML or arbitrary documents without a head. Only HTTP IPv4 loopback is allowed for explicit fixture navigation. Navigation and resource delegates deny other destinations; this does not replace process-level network isolation (e.g. WebSockets). Do not load untrusted content. See the repository skill for the sole calling convention.

## Typed SDK and scheduling

The [repository skill](../.agents/skills/wisp/SKILL.md) is the usage contract. One async operation is either returned or blocked on. Extraction derives compile a field schema for one DOM pass; raw attribute values remain relative, missing fields are null, and document projections omit unnecessary layout work. Indexed snapshots retain only the latest bindings in the document; they check node identity, connection and label before input. They are not an isolation boundary.

Navigation, suspended evaluations, DOM waits and reads yield between events without transferring Servo to another thread. A separate trusted local worker uses private stdio and a new Servo instance for storage isolation; no remote daemon or external browser. Separate processes do not replace sandboxing.

## Cooperative page execution and profiling

The owner rotates busy pages and polls only those with a local notification, a cancellation, or a due deadline. Frame delivery, load, URL, history, title, failure and JS callbacks wake the relevant page. Timer registration includes deferred paint. A future owns that page's lease entry for the full command. The bounded admission queue preserves per-page FIFO, including document reads, actions and close. An expired queued command is never started. Native CPU-bound execution cannot be preempted. Isolated worker IPC remains a separate transport boundary. Sync batches use a bounded number of reusable worker threads and async batches refill on any completion; both restore input order.

The in-process channel moves typed document reads, captures and navigation metadata; only the legacy value interface and isolated IPC need conversion. Dynamic text uses a cheap hint plus periodic complete fallback; only the final verified visible snapshot can pass. A scoped MutationObserver handles SDK DOM predicates, with fallback timers for styling, frame and shadow changes. Servo's public evaluation callback returns an immediate JS value, not a Promise settlement notification. Suspended expressions use a temporary result slot and adaptive checks with frame/title/URL wakeups. No console or network signaling, page-start script, timer overrides or global prototype changes are introduced by the scheduler.

Dirty frames are coalesced within one refresh interval. Input flushes pending rendering before dispatch. A host retains at most two retired software surfaces (each at most 2,097,152 pixels). Reuse requires matching size, unique ownership, no weak references and age under 120 ms. The owner releases expired entries on its next turn with a dedicated deadline, even without another SDK command. A close confirms handle removal, not immediate native heap reclamation. WebViews, global objects, document versions and storage lifetimes remain separate. HTTP cache directives and connection reuse stay entirely under the native network stack; no extra response cache, route changes or request suppression.

With WISP_PERF_TRACE=1 the owner emits aggregate durations, counts, high-water marks and optional Navigation Timing values at teardown. Unavailable timings stay absent. Elapsed spans can overlap; they are not CPU measurements. Measure wall time and process CPU independently without the trace flag.


### History delivery and multicore readers

The native load-completion and history messages arrive through separate
channels. For an explicit navigation without a current match, wait for a
history update within the original deadline (at most 150 ms). Recheck the
native observation, never fabricate a status or issue a duplicate request.

Use `browser.worker_pool(worker_path, count)` with a trusted local
`wisp-worker` build and 1–16 independent browser stores. Call
`pool.read_many(urls)` for ordered results, including individual failures.
Asynchronous callers await both operations. Workers take the next available
input, open a fresh WebView and close it after a verified read. A refusal
or verification page returns an error. Workers are not interchangeable for
session-sensitive workloads: cookies and storage can persist inside a worker
but are not synchronized between workers. Do not mix trust boundaries.
Both the parent and worker binaries must come from the same build.

## Raster ownership and WebRender allocations

Run `cargo run --locked --manifest-path tools/Cargo.toml -- prepare --fetch` before building the root workspace.
See [kernel sources](../vendor/kernel/README.md) for offline provisioning
and verified upstream sources. The four generated runtime dependencies are
local build inputs. The repository contains only their diffs and the
Wisp-specific raster helper, not a Servo checkout.

Network requests and response metadata remain independent. After a successful
response, a per-pipeline directory compares the full input before reusing
immutable pixels. It accepts only safe, same-origin responses without
explicit CORS settings. Decoded bytes are weakly referenced. Only live,
identical static allocations share a renderer registration. Individual
evictions count down registrations and pipeline clear deduplicates deletes.
An unused image key can be returned to the key queue before publication.
Animated images keep their own playback state. Non-interlaced opaque RGB8
PNGs can stream into a final RGBA buffer. Other paths keep the upstream
decoder, orientation and alpha handling.

Overlapping painters on one owner may share WebRender frame chunks and
Rayon workers through weak handles. GL resources, images, scenes and font
namespaces remain separate. Deinitializing a renderer purges only recycled
chunks. Smaller starting texture atlases and upload buffers grow on demand;
the viewport, source dimensions, mipmaps, antialiasing and frame cadence
are not reduced. The original per-backend upload method remains in use.

### Opaque raster planes and admission

The pinned source overlays also connect servo-pixels and servo-paint-api
to wisp-plane. In-process opaque RGB8 rasters can stay in an immutable plane
through layout, image-key registration and WebRender's resource cache. The
renderer expands full RGBA bytes in one private buffer at upload time. The
input remains live for re-upload after texture eviction. Image snapshots
preserve exact colors and dimensions, and IPC has a raw fallback.

The scheduler alternates small bursts of synchronous WebView construction
with native delivery and ongoing operations. It does not lower the configured
batch width. An open and its later close never exchange places in the queue.
