# Tasks

- [x] 1. Close the downstream connection in `relay_readonly_body` when a chunked catalog body ends on overflow, incomplete read or read error after headers were sent.
- [x] 2. Convert `STREAM_BUFFER_LIMIT` from held events in the main SSE loop into the shared `buffer_limit` result.
- [x] 3. Recompute the provider-bound hold flag from the current degradation state on every stream read.
- [x] 4. Send 504 deadline or 502 unreadable-body responses when a degraded-retry HTTP error body cannot be read.
- [x] 5. Remove the response value from `VALUES` in `upstream_client::close`, and close the upstream error response on the unreadable-body path in `exchange_retry::http_error`.
- [x] 6. Count JSON `responses_completed` only for `completed` status and record `response_incomplete` otherwise.
- [x] 7. Add a listener regression test for the JSON incomplete counter.
- [x] 8. Run `cargo fmt --check`, the workspace tests, `cargo clippy --workspace --all-targets --locked -- -D warnings` and `ethos lane format --check`.
- [x] 9. Obtain an independent review and resolve its findings.
- [x] 10. Run the full Proof.
