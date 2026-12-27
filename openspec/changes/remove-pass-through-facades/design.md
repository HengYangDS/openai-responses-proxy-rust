# Design

## Context

The crate dependency direction makes each crate's module root a public interface for the next crate. Several roots kept a wrapper for every internal function, left over from the port. Serving calls the relay crate through `relay::relay`, `relay::status`, and a handful of state functions; lifecycle calls serving submodules directly and never uses the top-level serving wrappers. The wrappers add no behavior and hide which calls can fail.

## Goals / Non-Goals

**Goals:**

- Keep only entry points with real callers.
- Make infallible entry points return their value instead of `Result`.
- Keep behavior and wire output unchanged.

**Non-Goals:**

- Moving code between internal relay modules.
- Changing the downstream transport seam or exchange state (later candidates).

## Decisions

**Keep the small relay interface.** The seven used relay entry points stay on the relay module root, because the internal modules remain private. The serving root keeps only its submodule declarations; lifecycle already imports those submodules.

**Delete test-only and diagnostic wrappers.** `format_diagnostic` is reachable inside the recovery module through its private `diagnostic` submodule; the test calls that directly. Functions that returned `Ok(...)` unconditionally lose the `Result`.

**Delete what the wrappers hid.** Once the wrappers are gone, the compiler marks the resolver pool, IDNA helpers, `urlopen_direct`, `deadline_opener`, exception-context logging and cooldown test accessors as dead. They have no product caller, so they are deleted rather than kept behind an allow attribute. `resolver_status` stays on the status payload and reports the empty resolver state (no threads, pending, resolved or failed lookups).

## Risks / Trade-offs

- Removing public functions is a breaking change for any out-of-workspace consumer; the product is a binary and no workspace caller exists.
- The compiler and the architecture tests catch missed callers.
