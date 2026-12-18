# Servo network traits 0.9.0 — Wisp document status observation

Source: the servo-net-traits 0.9.0 crates.io package from the Servo Project Developers. Upstream package SHA-256: `834bd68f32a2e2e0f1469062b6e9470056309fa0d8ab7b0ee9e92e40d514ebb7`. The Rust sources here, including the two local insertions, retain their [MPL-2.0](https://mozilla.org/MPL/2.0/) notices. This directory is not a second browser engine.

Only library sources and the normalized manifest are included. The manifest disables publishing, omits the upstream test targets, and adds the in-process wisp-navigation dependency. In request.rs the request builder identifies a top-level document request. In lib.rs the FetchTaskTarget callback observes the main response just before the original callback runs. No response bodies, cookie values or raw headers are copied into Wisp. No request is replaced, retried or intercepted.

Keep this patch aligned with the exact Servo release. On upgrade, compare the original library with this copy, re-evaluate the two insertion points, and run the workspace navigation contract before updating the recorded hash. Both Servo and Wisp must resolve the same local wisp-navigation package instance. The registry distribution includes this patch in the engine workspace; the application needs no patch table.

The request builder additionally supplies a fixed allowlist of caller-configured language and client-hint values only for registered loopback compatibility fixtures. It never copies credentials or captures response bodies. The unconfigured path retains the original transport and observation behavior.
