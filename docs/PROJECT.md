# Wisp architecture: headless Servo

The root Cargo workspace is authoritative. It contains one browser engine, pinned to Servo 0.9.0. The former Zig workspace and native SDK implementation are historical source, not a fallback.

| Package | Responsibility |
| --- | --- |
| crates/wisp | Public Browser, Page, locator, snapshot, document session and async Task |
| crates/wisp-core | Configuration, errors, IDs, document, geometry and response types |
| crates/wisp-navigation | Request identity and a bounded document status slot per live WebView |
| crates/wisp-runtime | Single owner thread, bounded queue, reply channels, cancellation and page leases |
| crates/wisp-servo | Servo builder, software context, WebView delegate, input and JS callbacks |
| labs/servo-headless | Loopback-only acceptance driver calling the same Servo adapter |

## Execution

One Servo instance and its WebViews live on the owner thread. The SDK exchanges owned requests and results. Engine wakeups and SDK notifications share a capacity-one wake channel. Commands execute serially; a waiting expression can delay operations on another page. Each queued job has a deadline; dropping pending work requests cooperative cancellation. A native hang is not interruptible by this mechanism. A timed-out navigation invalidates its page to avoid reusing a late completion.

Page IDs increase within the runtime. WebViews hold weak leases so closing the last live SDK handle releases the view. After shutdown the owner drops pages before Servo. The process can initialize Servo once. The adapter rejects a restart after teardown rather than entering Servo's one-shot options initialization or a previously shut down JS engine. The engine delegate treats backend disconnection as terminal and the worker drops outstanding reply senders.

## Document model

The software context supplies layout and hit testing without a window. No framebuffer is read back. Raw Promise results require explicit settlement before JSON conversion. The expression bridge executes in the page realm; it is not an isolation boundary. Scripts and extracted content are untrusted. Only a matching native response can establish the transport outcome. An HTTP error takes precedence over text in a rendered error page. The explicit Fetch API exposes its own response status only.

Markdown and role extraction inspect the main DOM and computed styles, not subframes or closed shadow trees. Hidden, disabled and offscreen are distinct: an offscreen element can be scrolled into view. Coordinates are CSS pixels, not proof of visibility on a physical display.

Document::children(None) yields semantic roots. Pass Some(index) to enumerate direct children. Document::actions() retains indices into the same full document. Use that method, not the convenience filtered list, when resolving parent references.

## Navigation evidence and history

Page::last_nav reads the native WebView URL, load phase and lifetime counts. Servo 0.9.0 passes the pending request to WebViewDelegate::load_web_resource, not the eventual network response. LoadStatus::Complete is a lifecycle event, not status 200. The local [servo-net-traits patch](../vendor/servo-net-traits/README.md) records the request UUID at document creation. The response callback attaches the status or network error and a challenge flag to that request before it forwards the original metadata. Events from other views, subresources or superseded request IDs cannot overwrite it. Only a per-process keyed hash of the target URL (including query but excluding fragment) is retained for correlation. A different committed URL, e.g. after a pushState path change, yields no match. The registration is removed when the tab drops.

Nav::status stays None when evidence is absent. HTTP(S) pages without metadata return Unverified, not Content. open_result holds the owner through arrival and classification, even when another task is queued. Never issue a second HTTP transaction to reconstruct the first. Session::get returns the actual Fetch response status and has its own disposition().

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

`open_document(url, required)` uses the same navigation and response observer as `open_result`, then checks the visible text of successive document snapshots under a single deadline. Matching is by substring with whitespace normalization and ASCII case folding; it does not rewrite the returned text. The selected snapshot supplies the text, Markdown, semantic nodes and page identity together. Only `Content` carries a document. A response error takes priority over any text. A changed URL cannot satisfy the original read. When text was requested and a successful document initiates its own same-URL replacement, discard the old snapshot. Wait under the original deadline for both a new main-document request and a new completed 2xx load before collecting a fresh snapshot. The reader never starts that replacement. Unverified final responses, challenges, refusals and errors have no payload. If a read terminates during a still-pending replacement, a subsequent explicit open discards the unfinished view to prevent a late completion from crossing commands; this can reset that view’s history and session storage. The owner processes Servo events while waiting but does not run another SDK job in the middle. A timeout indicates missing content, not a new network attempt.
