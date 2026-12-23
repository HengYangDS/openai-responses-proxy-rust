# Design

## Context

ADR-030 declares Linux user systemd supervision with `KillMode=control-group`, bounded stop/start upgrades, and active-generation rollback. On 2026-12-24 that path was exercised on a dedicated temporary Debian bookworm amd64 OrbStack machine running systemd as PID 1 and a running user manager with linger enabled. The tested binary was built for `linux-x86_64`; release assets were locally signed fixtures for 0.1.0 and 0.1.1 in the product release namespace. The run did not touch the existing `lightxtreme-egress-lab` machine.

## Goals / Non-Goals

**Goals**

- Record the observed Linux systemd acceptance in `CHANGELOG.md` and as ADR-031 in `rust/DECISIONS.md`.
- Preserve the distinction between observed isolated acceptance and formal release-chain proof.

**Non-Goals**

- No product behavior, release signing, or code changes.
- No repeat of the acceptance run or change to host state.

## Decisions

### D1. One `Changed` changelog entry under `Unreleased`

Keep a Changelog's standard categories do not include verification; one `Changed` bullet records the acceptance evidence without claiming a product behavior change.

### D2. ADR-031 records scope and limits

ADR-030 owns the design decision. ADR-031 records the acceptance context, observed steps, unit evidence, and the unproved scope: locally built binary and locally signed fixtures, not the formal published release chain.

## Risks / Trade-offs

- [Local fixture key not preserved in evidence] → the acceptance record names the fixture method; the private key remains outside the repository and can be regenerated for another run.

## Migration Plan

Revert the two documentation entries and this Change record if the record needs correction.
