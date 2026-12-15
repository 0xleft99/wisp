# Browser decisions

- Use Zig and Rust for product code. HTML and JavaScript in tests exercise web content; they are not a second automation runtime.
- Keep the V8 backend and existing C ABI. Full is the default build. Core omits document export, not the byte decoder or Canvas path painting. The two profiles have independent installation prefixes.
- Ordinary navigation is resource-capable by default. Protocol mode and explicit masks remain constrained. Skipped network images must not report successful downloads.
- A replacement iframe inherits its predecessor's outstanding parent load slot. Ignore obsolete initial tasks by loader ID. A queued load event is distinct from the ready-state transition.
- Check message destinations at delivery. Initial blank documents inherit their creator's origin except where sandbox isolation applies. An opaque origin's public serialization is not an identity.
- Local storage is origin-scoped. Session storage adds the top-level frame ID; opener copies are independent and reloads keep the tab identity.
- Do not infer geometry from site names or CSS class strings. Report initial intersections and threshold changes. Background APIs are limited to the documented session-based scope; do not report persistence across browser sessions.
- Stream clones use a shared reader and separate branches. Locked or already consumed bodies fail instead of returning empty data.

## 2026-12-16

- Reuse native Rust layout and font libraries rather than adding a GUI or image-based geometry lookup. Cache only numeric results in Zig and drop all transient tree state after a layout pass.
- Keep registrations and cache entries in the current session only. Use a separate worker context, validate origin, script MIME and scope, and reject unsupported registration types. No persistent agent process.
- Distinguish access outcomes, network errors and render failures from empty and readable documents in both JSON and the SDK. Require content checks on the caller side.

- Use a visible browser as a reference for synthetic documents, not as a production dependency. Compare content and style values on identical bytes; never infer a browser deficiency solely from an HTTP refusal. Keep style references and parser fixtures local to the test suite.
