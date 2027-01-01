# Tasks

- [ ] 1.1 Add the `RelayContext` skeleton with owned sub-states and a constructor from the runtime source; keep existing public behavior through the context.
- [ ] 1.2 Move settings, clock, and admission state into the context and migrate their callers.
- [ ] 1.3 Move telemetry, cooldown, refusal throttle, upstream client, and response registry into the context and migrate their callers.
- [ ] 1.4 Make serving own the context, pass it through `server.rs` handlers, and remove the process-global entrypoint state.
- [ ] 1.5 Replace global test locks with per-test contexts and add a two-context isolation test.
- [ ] 1.6 Verify workspace tests, clippy, format, docs, and independent review.
