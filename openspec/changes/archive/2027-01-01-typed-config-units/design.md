# Design

## Context

`Settings` stores `port: i64` and six timeout values (`upstream_timeout`, `upstream_read_timeout`, `request_body_timeout`, `catalog_timeout`, `watchdog_interval`, `watchdog_max_backoff`) as `f64`. `listener_port` validates the port range but returns the bare integer; relay settings accessors return `f64`.

## Goals / Non-Goals

**Goals:**

- Make the port and timeout units explicit in the configuration and relay settings types.
- Keep existing validation messages and defaults unchanged.

**Non-Goals:**

- Changing the lifecycle `InstallationContext` port, CLI option port or JSON configuration schema; those boundaries keep `i64` and convert at the edge.
- Adding new unit types for log byte limits or integer settings.

**Survey.** A small value-type addition in the runtime crate; no dependency or external mechanism.

## Decisions

`Port` wraps `i64`; `Port::new` rejects values outside `1..=MAX_TCP_PORT`, and `Display` prints the number. `Seconds` wraps a finite `f64 >= 0.0`; `Seconds::new` rejects non-finite and negative values. Both derive `Clone, Copy, Debug, PartialEq, PartialOrd` and expose `get()`.

`listener_port` returns `Result<Port>`, converting the validated integer; `load` wraps each validated timeout in `Seconds`. Relay settings accessors return `Seconds`, and the relay call sites read `.get()` when computing deadlines or passing timeouts to readers. The lifecycle watchdog reads `settings.port.get()`.

## Risks / Trade-offs

- The relay call sites become slightly more verbose with `.get()`; the types make the unit explicit at every settings read.
- The lifecycle and CLI keep bare integers at their external boundaries, so conversion happens once where the port enters the runtime configuration.
