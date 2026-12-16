# Remaining validation gates

1. Investigate the unfiltered Zig run with isolated time limits. Keep the known `document.write`, scroll/position, console, message-event and request-header failures visible. Compare parent and candidate before attributing any failure to a change.
2. Validate Linux x86_64 packaging and the separate Full build. The local Core CLI and shared library are alternative products; do not sum both for a single deployment.
3. Grow the standards test corpus for mixed inline/block layout, bidi and complex shaping, repeated tracks, transformed clipping, varied response metadata, streaming backpressure and service-worker update races. Track size, launch and long-run memory separately from functional pass rates.
4. A package-detail acceptance run requires actual page content, not a status code or registry metadata. On an access challenge, denial or rate limit, stop. Do not treat changes to browser standards support as proof that a site accepts the agent.
5. Extend CSS comparisons to percentage padding, nested variables, mixed priority shorthands and transformed coordinates. Verify scroll and layout expectations against a visible reference before changing the engine. Isolate independent message tests so that listeners on the same window cannot accidentally consume another case's message.
6. Check pending request uploads and body size limits before expanding beyond buffered HTTP transport. Compare nested scrollports with borders, writing modes, reflow, percentage sizing and scroll margins. The fallback for boxes without explicit overflow is still approximate.

## Local verification

Build Core as shown in the [README](../README.md), then run `browser_environment` with `--environment --stress` and the matching `--cli` path. Filter the engine runner with `make test F="Fetch: browser request and response comparison"`, `make test F="StyleManager: browser document comparison"`, `make test F="MediaQuery"`, `make test F="WebApi: Element#flow_v2"`, `make test F="WebApi: async stream tee"`, `make test F="WebApi: service worker lifecycle"`, `make test F="WebApi: origin cache storage"`, `make test F="WebApi: Canvas"` and `make test F="PageResult:"`. These focused checks do not replace unfiltered regression testing. See [security scope](SECURITY_SCOPE.md).
