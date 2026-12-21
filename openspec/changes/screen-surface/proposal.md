## Why

ETHOS R-65 (Screen Surface) reports two gaps in `rust/crates/cli/src/main.rs` (`screen-output` and
`structured-logging`) at `dev`, and the same scan on this lane also reports `structured-logging` in
`rust/app/src/original.rs`. Both files write standard output or standard error with `println!` or
`eprintln!` outside a declared presentation module. The pinned ETHOS 0.2.0-beta.17 rejects `[screen]`
in `.ethos/profile.toml`, so the `[screen].modules` declaration waits for the 0.2.0-beta.18 rebind.

## What Changes

- `rust/crates/cli/src/presentation.rs` is the CLI executable's presentation module; `main.rs`
  renders the version, help and usage refusal frames through it.
- `rust/app/src/presentation.rs` is the front door's presentation module; `original.rs` reports an
  unavailable original through it.
- The rendered output stays byte-for-byte what the scaffold and front door produce today; no
  command behavior, exit code or replay case changes.
- The `[screen].modules` declaration is deferred in `tasks.md` until the repository's ETHOS pin
  accepts `[screen]`.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

None: the output text, exit codes and replay results do not change; `skip_specs: true` records that.

## Impact

`rust/crates/cli/src/main.rs`, `rust/crates/cli/src/presentation.rs`, `rust/app/src/main.rs`,
`rust/app/src/presentation.rs`, `rust/app/src/original.rs`, and later `.ethos/profile.toml`.
