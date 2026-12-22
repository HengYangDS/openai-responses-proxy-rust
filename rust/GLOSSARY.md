# Glossary

Domain terms of the original and their names in the Rust port. Add terms as units bring them.

| Term                      | Meaning                                                                                                                                   | Rust name                |
| ------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------- | ------------------------ |
| Upstream origin           | The scheme, canonical authority, and base path named by the request path; keys cooldowns and pooled connections.                          | `relay::UpstreamOrigin`  |
| Request addressing        | `/<scheme>/<authority>/<base path>/responses` and `/models`; the request path names the upstream and the proxy keeps no registry.         | `relay` routing          |
| Local client              | A native local client; a data request carrying `Origin`, `Sec-Fetch-*`, or a non-loopback `Host` is refused with `local_client_required`. | `relay::admission`       |
| Admission                 | HTTP framing and body admission before replay interpretation: one ASCII decimal length, bounded body, monotonic deadline.                 | `relay` admission        |
| Projection                | The minimum transport changes that make a Responses request provider-portable.                                                            | `protocol`, `relay`      |
| Replay                    | Portable reconstruction of conversation items and their relationships for continued agent work.                                           | `protocol::replay`       |
| Recovery                  | Bounded, response-keyed attempts to repair a failed Responses exchange; never restores provider IDs, ciphertext, or an older body.        | `protocol::recovery`     |
| Cooldown                  | A per-upstream-origin pause after a `429` or an exhausted `503`.                                                                          | `relay` cooldown         |
| Responses exchange        | One client request and its upstream response, including an SSE stream.                                                                    | `relay`                  |
| SSE integrity             | Framing, event ordering, and terminal-event checks over a streamed Responses answer.                                                      | `relay` SSE              |
| Listener identity         | The loopback address and port the proxy serves on; default port `8792`.                                                                   | `serving::listener`      |
| Handoff                   | Listener-transfer state that moves a live listener between processes without dropping accepted connections.                               | `serving::handoff`       |
| Watchdog                  | The native supervised process that keeps the proxy running.                                                                               | `lifecycle::supervision` |
| Lifecycle transaction     | Admitted, Prepared, Materialized, Activated, and recovery states of an install, upgrade, rollback, or uninstall.                          | `lifecycle::transaction` |
| Payload generation        | An immutable installed payload selected by one durable selector.                                                                          | `lifecycle::payload`     |
| Native service projection | The launchd or systemd user service registration owned by the lifecycle.                                                                  | `lifecycle::deployment`  |
| Installed state           | The manifest-owned record of the installed payload, selector, and service projection.                                                     | `lifecycle::installed`   |
| Human surface             | Scannable lifecycle state and one safe next action.                                                                                       | `cli::presentation`      |
| JSON surface              | Stable, secret-free machine evidence.                                                                                                     | `cli::outcome`           |
| Structured log            | Bounded structured events with no prompts, tokens, headers, bodies, or raw upstream payloads.                                             | `serving` logs           |
