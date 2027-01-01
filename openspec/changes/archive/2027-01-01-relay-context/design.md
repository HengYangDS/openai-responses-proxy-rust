# Design

## Context

`rust/crates/relay/src/relay.rs` exposes free functions (`configure_runtime`, `begin_handler`, `relay`, `snapshot`, `status`, `resolver_status`) that read and write module-level static state: `settings::SETTINGS` (`LazyLock<Mutex<Option<RelaySettings>>>`), `admission::STATE` (`Mutex<Admission>`), `cooldown::FAILURES`, `telemetry::METRICS`, `responses::THROTTLE`, `upstream_client::CLIENT` and its thread-local response maps, and `clock::FROZEN`/`START`. `serving::entrypoint` keeps its own process state in `PROCESS` and `CONFIGURED_SOURCE`, calls `configure_runtime`, and `server.rs` calls `begin_handler` and `relay` without any instance argument. Tests serialize around `settings::CONFIGURE_LOCK` and `admission::TEST_LOCK` and freeze the process clock.

## Goals / Non-Goals

**Goals:**

- One explicit `RelayContext` carries all relay runtime state for one listener instance and for one test; it is passed at the crate boundary and bound to the current thread only for the duration of one relay call.
- Removing the process-global mutable state removes the need for global test locks and lets tests freeze the clock per context.
- Wire behavior, configuration keys, status JSON fields, counter names, and log formats stay byte-for-byte compatible.

**Non-Goals:**

- Changing the configuration schema, the CLI, or any HTTP contract.
- Making relay state durable across restarts.
- Replacing process-wide immutable data such as the resolver cache if it holds no per-instance state.

## Decisions

`RelayContext` is a struct in the relay crate whose fields are owned sub-states: validated `Arc<Settings>` and proxy-log path, admission counters behind one mutex, cooldown map behind a mutex, metrics behind a mutex, refusal throttle, clock origin and optional frozen value, upstream client returned from a `OnceLock` inside the context, response registry behind a mutex, and a response-id counter. Sub-states stay private; the public surface is the context constructor plus methods for the operations `relay.rs` exposes today.

`RelayContext::from_source(source)` builds the context from the runtime environment map. An invalid configuration leaves defaults in place, matching the current `settings::configure` behavior. The serving entrypoint constructs one context in `configure` and passes it in `server::Bindings` to the listener, status bindings, and every connection handler.

At the crate boundary the context is explicit: the server calls `context.begin_handler()` and `context.relay(...)`, and the status binding calls `context.status(...)`. Inside `relay`, the context binds itself on the current thread for the duration of the call (`scope`), and relay-internal modules resolve the bound context through a small accessor instead of taking a parameter through every private function. No non-test build keeps a fallback context: calling an internal accessor without a bound context panics. The scope function and its guard are crate-private and the guard is `!Send`, so a scope cannot be created on one thread and dropped on another. Tests get one fresh default context per thread and can bind a custom source or freeze only that context's clock.

`serving::entrypoint::configure` returns the configured context and source instead of storing them in a process-global map, and `run` consumes it. `PROCESS` becomes a write-once `OnceLock` holding only the loaded payload identity, which is process metadata rather than relay state. The operational log file keeps one process-wide lock so two contexts in one process do not interleave writes to the same file.

`clock` becomes a small `Clock` inside the context: the monotonic origin is captured at construction, and test code freezes only its own context. `upstream_client` keeps one `Client` per context; response state is keyed by the context's response counter in a context-owned map instead of thread-local maps, with one mutex per response state so concurrent readers do not serialize.

## Risks / Trade-offs

- The internal accessor is thread-scoped: a relay call that spawns work onto another thread would find no bound context. Relay does not spawn threads; the rule is recorded in the module documentation, the scope guard is crate-private and `!Send`, and the isolation test covers independent admission, telemetry, and clock state across two contexts on one thread.
- Context fields are shared across concurrent handler threads; lock scopes stay short and must never nest across sub-states to avoid deadlocks. The existing single-mutex admission and metrics scopes are kept separate.
- Per-context HTTP clients cost one client per context; production has one context and tests create only a few.
- Thread-local response maps move into a shared map; access patterns must keep response lifecycle cleanup equivalent to avoid unbounded growth.
