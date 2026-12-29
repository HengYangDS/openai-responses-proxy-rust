---
subject: openai-responses-proxy-rust:decision-0002-native-install-and-upgrade
role: decision
state: canonical
decision_id: DR-0002
decision_status: accepted
date: 2026-12-23
relations:
  part_of: README.md
  updated_by: DR-0004
---

# DR-0002: Native Install Transaction, Supervision, and Bounded Upgrade

## Context

`install` verified its input paths and returned the message “native release installation is not available”; the watchdog mode, native service adapters, payload transaction, and health proof were absent. The product could not install, upgrade, recover, reload, roll back or uninstall its own native user service.

## Decision

Admit only signed release assets in the product release namespace and for `macos-arm64` or `linux-x86_64`; materialize each release as an immutable generation guarded by a canonical journal and command snapshot; supervise through a macOS launchd agent or Linux systemd user unit that runs the product watchdog; record success only after `/healthz` proves the candidate identity, acceptance, and process ownership. Upgrade and rollback use bounded stop/start supervision rather than the protocol-v2 listener handoff; the installed configuration owns the listener port once a generation is selected, and `--port` only decides a first installation unless explicitly passed on upgrade. Linux supervision uses `KillMode=control-group`. Every lifecycle command follows the selected active generation rather than the highest retained version, so rollback never repoints the command or reloads the rolled-back successor. The command snapshot is stored with a copy of the prior installed release record, and rollback or recovery restores both. Recovery rolls back `materialized`, `activated`, and `recovery_required` states, recreates the prior native service, completes `finalized` retention, and resumes terminal disposal; purge treats an already-absent declared file as disposed so it can be retried.

## Alternatives Rejected

- **Keep the zero-downtime listener handoff for lifecycle deployment:** rejected because bounded stop/start supervision is simpler to verify and leaves the handoff protocol inside the serving domain. (Replaced by [DR-0004](dr-0004-remove-serving-handoff-protocol.md).)
- **Select the highest retained version:** rejected because rollback would then repoint the command and reload the rolled-back successor.
- **Support Windows:** rejected because the product targets only `macos-arm64` and `linux-x86_64`.

## Consequences and Boundary

Installation and upgrade briefly interrupt the proxy while the service is rebound; this replaces the earlier zero-downtime handoff plan for lifecycle deployment while the handoff protocol remains available inside the serving domain. (Replaced by [DR-0004](dr-0004-remove-serving-handoff-protocol.md).) The native installer is no longer a bounded boundary. Windows remains unsupported. A failed installation leaves no service, command, selector, or installed record; a failed upgrade or rollback restores the prior projection and native service.

## Evidence and Revisit

The native install transaction, supervision, and recovery paths live in `rust/crates/lifecycle/` and are covered by the workspace test suite and the full Proof gates. On 2026-12-28 the published `v0.3.0` and `v0.3.1` kits installed and upgraded the macOS host service; on 2026-12-29 the same host service rolled back to `v0.3.0`, was upgraded to `v0.3.1` again from the published kit, then ran a reload (listener pid changed), a launchd stop and start (all product processes removed and service restored), a purge uninstall (command, agent, service and state removed) and a fresh `v0.3.1` install that restored service (local evidence under `build/evidence/macos-lifecycle-0.3.1/`). On 2026-12-28 the published `v0.3.0` and `v0.3.1` Linux kits ran install, upgrade, rollback, reload, stop/start and purge on a temporary Debian bookworm amd64 virtual machine (recorded in [DR-0003](dr-0003-linux-systemd-acceptance.md)). The Linux evidence is from a temporary virtual machine, not a real user host, and Windows remains unsupported and untested.
