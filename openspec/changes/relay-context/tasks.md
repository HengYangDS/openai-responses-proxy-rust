# Tasks

- [x] 1.1 Add `RelayContext` with owned sub-states and a constructor from the runtime source, with scoped binding for relay-internal accessors.
- [x] 1.2 Move settings, clock, and admission state into the context and migrate their callers.
- [x] 1.3 Move telemetry, cooldown, refusal throttle, upstream client, log byte counter, and response registry into the context and migrate their callers.
- [x] 1.4 Make serving own the context in `Bindings`, pass it through `server.rs` handlers, remove the process-global configured source, and make the process bootstrap identity write-once.
- [x] 1.5 Replace global test locks with per-test contexts and add a two-context isolation test.
- [ ] 1.6 Verify workspace tests, clippy, format, docs, and independent review.
