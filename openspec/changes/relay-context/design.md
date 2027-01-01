# Design

## Context

`rust/crates/relay/src/relay.rs` exposes free functions (`configure_runtime`, `begin_handler`, `relay`, `snapshot`, `status`, `resolver_status`) that read and write module statics: `settings::SETTINGS` (`LazyLock<Mutex<Option<RelaySettings>>>`), `admission::STATE` (`Mutex<Admission>`), `cooldown::FAILURES`, `telemetry::METRICS`, `responses::THROTTLE`, `upstream_client::CLIENT` and its thread-local response maps, and `clock::FROZEN`/`START`. `serving::entrypoint` keeps its own process state in `PROCESS` and `CONFIGURED_SOURCE`, calls `configure_runtime`, and `server.rs` calls `begin_handler` and `relay` without any instance argument. Tests serialize around `settings::CONFIGURE_LOCK` and `admission::TEST_LOCK` and freeze the process clock.

## Goals / Non-Goals

**Goals:**

- One explicit `RelayContext` carries all relay runtime state for one listener instance and for one test.
- Removing the process-global mutable statics removes the need for global test locks and lets tests freeze the clock per context.
- Wire behavior, configuration keys, status JSON fields, counter names, and log formats stay byte-for-byte compatible.

**Non-Goals:**

- Changing the configuration schema, the CLI, or any HTTP contract.
- Making relay state durable across restarts.
- Replacing process-wide immutable data such as the resolver cache if it holds no per-instance state.

## Decisions

`RelayContext` is a struct in the relay crate whose fields are owned sub-states: validated `Arc<Settings>` and proxy-log path, admission counters behind one mutex, cooldown map behind a mutex, metrics behind a mutex, refusal throttle, clock origin and optional frozen value, upstream client returned from a `OnceLock` inside the context, response registry behind a mutex, and a response-id counter. Sub-states stay private; the public surface is the context constructor plus methods for the operations `relay.rs` exposes today, and internal modules take `&RelayContext`.

`RelayContext::from_source(source)` builds the context from the runtime environment map. An invalid configuration leaves defaults in place, matching the current `settings::configure` behavior; the serving entrypoint constructs the context once and fails startup only where it fails today. `serving::entrypoint` replaces `PROCESS`/`CONFIGURED_SOURCE` with the context it creates and passes `Arc<RelayContext>` to the listener and each connection handler.

`clock` becomes a small `Clock` inside the context: the monotonic origin is captured at construction, and test code freezes only its own context. `upstream_client` keeps one `Client` per context; response state is keyed by the context's response counter instead of thread-local maps.

## Risks / Trade-offs

- The refactor touches most relay modules; each migration step must keep the full workspace test suite passing, and the final parity is checked by the existing behavior and property suites.
- Context fields are shared across concurrent handler threads; lock scopes stay short and must never nest across sub-states to avoid deadlocks. The existing single-mutex admission and metrics scopes are kept separate.
- Per-context HTTP clients cost one client per context; production has one context and tests create only a few.
- Thread-local response maps move into a shared map; access patterns must keep response lifecycle cleanup equivalent to avoid unbounded growth.
