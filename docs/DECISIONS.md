# Browser decisions

- Use Zig and Rust for product code. HTML and JavaScript in tests exercise web content; they are not a second automation runtime.
- Keep the V8 backend and existing C ABI. Full is the default build. Core omits document export, not the byte decoder or Canvas path painting. The two profiles have independent installation prefixes.
- Ordinary navigation is resource-capable by default. Protocol mode and explicit masks remain constrained. Skipped network images must not report successful downloads.
- A replacement iframe inherits its predecessor's outstanding parent load slot. Ignore obsolete initial tasks by loader ID. A queued load event is distinct from the ready-state transition.
- Check message destinations at delivery. Initial blank documents inherit their creator's origin except where sandbox isolation applies. An opaque origin's public serialization is not an identity.
- Local storage is origin-scoped. Session storage adds the top-level frame ID; opener copies are independent and reloads keep the tab identity.
- Do not infer geometry from site names or CSS class strings. Report initial intersections and threshold changes. Unsupported background registration and cache APIs are not advertised as successful implementations.
- Closed stream bodies can be copied without draining the original; an active/locked stream is not silently cloned into an empty body. Full asynchronous stream tee remains separate work.
