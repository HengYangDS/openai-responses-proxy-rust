# Proposal

## Why

The owner wants `openai-responses-proxy` rewritten completely in Rust as a pure Rust standalone
repository and product. The Python original stays in place as the behavioral reference only, and
the owner allows breaking changes where an essential design serves the product better. The
scaffold change created the workspace and its quality gates; this change replaces the product's
six packages with Rust implementations ported one unit at a time and verified against recorded
behavior.

## What Changes

- Replace the Python product packages (`runtime`, `protocol`, `relay`, `serving`, `lifecycle`,
  `cli`) and their root modules with Rust crates in the existing `rust/` workspace.
- Ship one executable, `openai-responses-proxy`, that carries the lifecycle CLI and the loopback
  proxy server mode, with native service ownership on macOS and Linux.
- Keep the wire-visible contracts from ADR-004 (request addressing, default port, environment
  prefix, Responses projection and replay, `local_client_required`, bounded recovery, HTTP and
  SSE integrity) and the exit and status codes. Change human-facing text, configuration format,
  and internal structure where the design benefits (ADR-003).
- Replace the Python dependencies with Rust crates and native interfaces (ADR-005).
- Record the original's behavior with `rust-anything`, build a Rust front door that falls back
  to the original until each unit is wired, and lift to a pure Rust binary once every unit
  passes gate and `rust-anything obligations --check` lists nothing.
- This is a breaking change: the Rust product is a new installation and is not an in-place
  upgrade of an installed Python service.

## Capabilities

### New Capabilities

- `rust-product`: The Rust product's wire contract, lifecycle CLI, single-binary form, safety
  boundaries, and the proof that every ported unit matches the recorded behavior of the original.

### Modified Capabilities

## Impact

- Affects `rust/`, `openspec/changes/rust-rewrite/`, and the Rust quality gates in
  `.ethos/profile.toml` as the workspace grows.
- The Python source repository stays untouched as reference. A local ignored `reference/` copy
  lets `rust-anything` read the original; it is never tracked.
- `tools/` and `noxfile.py` of the original are out of scope.
