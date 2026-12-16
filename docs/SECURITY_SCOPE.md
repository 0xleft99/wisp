# Browser verification scope

Use only loopback fixtures for automated acceptance. The Rust example starts an ephemeral HTTP server, uses synthetic resources and never requires accounts, credentials, real captures or external pages. A mock challenge header, an ordinary denial and rate limiting are separate outcomes. Do not retry or interact with verification pages. A successful HTTP response alone does not establish useful content.

Public site checks require separate permission and an agreed test window. Record only the outcome, not credentials, headers, cookies, scripts or personal data. A site-specific exception, protection evasion, browser identity spoofing or solving production challenges is not an acceptance criterion.

Run untrusted pages only in an isolated worker with an egress policy and resource limits. The in-process library is not an OS security sandbox. Resource loading can cause extra requests; apply network restrictions to subresources and redirects as well. Do not put private fixtures, raw logs, binaries or local investigation reports into Git.

## Session boundaries

The local validation scripts run untrusted page code only within a disposable session. Service-worker registrations are limited to trustworthy origins and same-origin scripts, with scope confined to the script directory. State and cached data are in memory, not shared between browser sessions. The network egress policy remains mandatory: a document or a worker script can create additional requests. Only explicitly permitted public document reads may occur outside the local test matrix. Stop on a challenge or refusal and record the classification, not the response body or raw headers.

## Servo SDK

Treat DOM text, Markdown, attributes and JavaScript results as untrusted data. Browser handles share an engine, not independent security domains. Use separate restricted processes for distinct trust boundaries. Validation uses the synthetic local origin or an internal blank document only. The JS bridge runs in the page realm; never place secrets in evaluation expressions or diagnostic logs.

## Main-response metadata

Observe only responses already delivered by the Servo network stack. Do not re-fetch a page to infer its status. The optional document observer matches one request identifier per registered view and a process-local hash of the URL without the fragment. It stores a status or transport-error flag and an explicit challenge marker only, not raw headers, body data or cookies. Navigation and document fields are untrusted. Keep tests on synthetic loopback routes; never save a user's session during verification.

Opt-in compatibility profiles are restricted to owned HTTP IPv4 loopback fixtures in disposable processes. Use synthetic fields only and no account data. No public acceptance tests, protection interaction, session transfer or identity rotation. The fixture controls are not an egress sandbox. Keep network isolation outside the process.
