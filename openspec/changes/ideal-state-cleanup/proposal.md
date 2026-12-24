# Proposal

## Why

The repository still carries the rust-anything migration scaffolding (`rust/DECISIONS.md`, `GLOSSARY.md`, `HANDOFF.md`, `MAP.md`, `app-cases/`, obligation files, `research/`, workspace metadata and identifier sources) and the port's provenance comments. It also duplicates configuration defaults and helper functions between crates, and the relay ignores the validated runtime configuration because it reads its own hard-coded constants. These leftovers contradict the standalone pure Rust product.

## What Changes

- Delete the rust-anything migration files and their manifest, ETHOS profile, ignore-rule, and decision-index references.
- Move the durable native-install and Linux-acceptance decisions (ADR-030, ADR-031) into `docs/decisions/` as DR-0002 and DR-0003 and point existing references at them.
- Make the relay read its settings from `runtime::config::load` so configured timeouts, buffers, and log retention take effect; remove the relay's duplicated defaults and path logic.
- Merge the duplicated `posix_join` and `protocol` `pyval` helpers into one owner each.
- Remove Python port provenance comments from Rust sources and correct the stale `openai-responses-proxy` product name in the OpenSpec specs.

Out of scope: product behavior other than applying the configured relay settings, release artifacts, and archived OpenSpec Changes.

## Capabilities

### New Capabilities

None; `skip_specs: true` records internal cleanup with no spec delta.

### Modified Capabilities

None.

## Impact

- `rust/` tree, `rust/Cargo.toml`, `rust/crates/{runtime,protocol,relay,lifecycle}/src/`, `.ethos/profile.toml`, `.gitignore`, `docs/decisions/`, `docs/guides/install.md`, `CHANGELOG.md`, `openspec/specs/`, and this OpenSpec Change.
