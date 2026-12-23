## Context

See proposal.md - Why. ETHOS's Screen Surface standard asks each program to write its screen
streams from one presentation module, to send diagnostics to standard error through the language's
structured logger, and to declare those modules under `[screen].modules` in `.ethos/profile.toml`.
The installed ETHOS 0.2.0-beta.17 rejects the `[screen]` section, and its repository paradigm
matches raw Rust writes as `print!`, `println!`, `eprint!` and `eprintln!`.

## Goals / Non-Goals

- Goals: remove the reported `screen-output` and `structured-logging` gaps on this lane without
  changing any output byte, exit code or replay case.
- Non-Goals: the final CLI presentation (2-space JSON document with `schema_version` and outcome,
  terminal-width frames, colour, and a `tracing` logger) belongs to the `cli` unit of the rewrite;
  the `[screen].modules` declaration is blocked by the ETHOS pin.

## Decisions

- Each executable gets one presentation module that writes its streams through `std::io::Write`;
  all other modules return data or call the module.
- The human frames stay as they are today; `rust/crates/cli/tests/cli.rs` and the 34 app replay
  cases are the behavior contract.
- Alternative considered: add the `[screen]` section now. Rejected: the pinned 0.2.0-beta.17
  rejects the unknown section as an invalid profile, which blocks every prewrite.
- Surveyed with `tool-survey`: no installed skill, CLI or tool covers a Rust presentation module;
  the standard is ETHOS's Screen Surface section and the reference implementation (aigw-cli
  `internal/terminal`) is Go, so the minimal local module is built here.

## Risks / Trade-offs

- A later module that writes to the screen must go through the presentation module or be added to
  `[screen].modules`.
- `rust/app`, the generated fallback front door, was removed in the pure Rust conversion (ADR-010
  of `rust-rewrite`); only `rust/crates/cli/src/presentation.rs` remains.

## Migration Plan

After the ETHOS pin moves to 0.2.0-beta.18 or later, add `[screen]` `modules` listing the
presentation module, rerun the scan, and confirm both gaps stay closed.
