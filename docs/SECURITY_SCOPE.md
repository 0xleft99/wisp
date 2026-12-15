# Browser verification scope

Use only loopback fixtures for automated acceptance. The Rust example starts an ephemeral HTTP server, uses synthetic resources and never requires accounts, credentials, real captures or external pages. A mock challenge header, an ordinary denial and rate limiting are separate outcomes. Do not retry or interact with verification pages. A successful HTTP response alone does not establish useful content.

Public site checks require separate permission and an agreed test window. Record only the outcome, not credentials, headers, cookies, scripts or personal data. A site-specific exception, protection evasion, browser identity spoofing or solving production challenges is not an acceptance criterion.

Run untrusted pages only in an isolated worker with an egress policy and resource limits. The in-process library is not an OS security sandbox. Resource loading can cause extra requests; apply network restrictions to subresources and redirects as well. Do not put private fixtures, raw logs, binaries or local investigation reports into Git.
