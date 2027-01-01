# Proposal

## Why

Relay runtime state lives in module-level mutable static state: settings, admission counters, cooldown failures, telemetry metrics, the refusal throttle, the upstream HTTP client and response registry, the synthetic clock, and the serving bootstrap state. Tests must serialize through global locks and freeze a process-global clock, and a server instance cannot be isolated from another instance in the same process.

## What Changes

- Add a `RelayContext` owned by the serving runtime and passed through relay entry points, holding settings, admission counters, cooldown state, telemetry metrics, the refusal throttle, the clock, and the upstream client and response registry.
- Replace module-level accessor functions with methods on the context and per-instance sub-state; keep wire behavior, configuration keys, and status fields unchanged.
- Construct one context in the serving entrypoint instead of calling `configure_runtime` against process-global state; the server carries it for the lifetime of the listener.
- Replace global test locks with per-test contexts and add an isolation test proving two contexts keep independent admission, telemetry, and clock state.

## Capabilities

### New Capabilities

None; `skip_specs: true`.

### Modified Capabilities

None.

## Impact

- `rust/crates/relay/src/relay.rs` and the modules `settings`, `admission`, `cooldown`, `telemetry`, `upstream_client`, `responses`, `clock`, plus callers across exchange, recovery, retry, upstream I/O, and tests.
- `rust/crates/serving/src/serving/entrypoint.rs` and `server.rs` gain ownership of the context and pass it to each handler.
- Internal Rust API changes; CLI, configuration, HTTP status, and log formats stay the same.
