# Proposal

## Why

The product ships a lifecycle CLI whose `install` command only checks that `--asset` and
`--trust-anchor` name files and then returns `native release installation is not available`. The
native service adapter, watchdog mode, payload transaction and health proof are absent, so the
pure Rust product cannot install, upgrade, recover, reload, roll back or uninstall itself. A
verified signed release therefore has no supported path from a downloaded package to a running
supervised loopback proxy.

## What Changes

- **BREAKING** Admit only signed release assets in the product's release namespace and only for
  the `macos-arm64` and `linux-x86_64` platforms; refuse unsigned, foreign-platform, mutated or
  incomplete packages before any installation mutation.
- Materialize each admitted release as an immutable payload generation, guarded by a canonical
  transaction journal, a command symlink snapshot, manifest and receipt integrity checks, and a
  rollback that restores the exact previous selector and command.
- Install and upgrade through native user supervision: a launchd agent on macOS and a systemd
  user unit on Linux, each running the product's watchdog mode, which supervises one listener
  process from the selected generation.
- Prove the successor is serving before recording success: loopback health identity, accepting
  and not draining, with a process whose executable and role belong to the candidate generation.
- **BREAKING** Upgrade and rollback stop the current supervised runtime and start the target one
  instead of using the protocol-v2 listener handoff; the bounded interruption is recorded in
  `rust/DECISIONS.md`. The handoff protocol remains available inside the serving domain.
- Implement `recover` for every journal state, `reload` as a supervised restart, `rollback` to a
  verified retained predecessor, and `uninstall` with optional `--purge`; project service and
  runtime evidence into `status` and `doctor`.

Out of scope: zero-downtime lifecycle handoff, Windows supervision, changes to the release
package layout, and installation of any artifact whose signature or platform identity cannot be
proved.

## Capabilities

### New Capabilities

- `native-install`: signed native release admission, transactional payload installation, native
  user supervision, health proof, recovery, reload, rollback and uninstall.

### Modified Capabilities

None; the wire-visible proxy contract and the single-binary surface stay unchanged.

## Impact

- `rust/crates/lifecycle` gains artifact admission, candidate materialization, transaction
  execution and completion, native service adapters, process inspection, health reading and the
  watchdog loop.
- `rust/crates/cli` implements the lifecycle commands and watchdog internal mode; `status` and
  `doctor` report service and runtime evidence.
- `rust/DECISIONS.md`, `CHANGELOG.md`, `docs/guides/install.md`, `docs/reference/cli.md` and the
  product boundary pages record the new behaviour and the removed installation boundary.
