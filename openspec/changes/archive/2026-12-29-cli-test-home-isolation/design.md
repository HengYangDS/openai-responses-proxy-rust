# Design

## Context

`cli.rs` has one helper, `binary(arguments)`, used by four tests that run `--version`, `--help`, `--unknown` and `bogus`. It calls `Command::new(CARGO_BIN_EXE_...)` with no environment changes, so the child inherits the developer's real `HOME` and any product environment variables. `native_cli.rs` and the listener harness already isolate the environment; this helper is the remaining gap.

## Goals / Non-Goals

**Goals:**

- The cli surface tests cannot read or write the user's real home or product state.

**Non-Goals:**

- Unifying the test helpers across `cli.rs`, `native_cli.rs` and the listener harness; they have different lifetime needs (per-call root versus a root kept across install and status calls).
- Changing any product behaviour.

**Survey.** No new module or capability is created; the change edits one existing test helper. `tool-survey` was run and showed no installed tool covering an in-repo test-environment fix.

## Decisions

**Isolate inside `binary()`.** Every test in the file goes through this one helper, so clearing the environment there covers all of them. Each call gets its own temp directory named with the process id and a nanosecond timestamp, mirroring `native_cli.rs`, so parallel tests do not share a root. A `TempRoot` guard removes the root when it drops, so cleanup also runs if a spawn or assertion panics; the tests only assert captured stdout, stderr and exit code, so nothing needs the directory afterwards.

## Risks / Trade-offs

- Clearing the environment could break a future test that relies on an inherited variable; that test should set the variable explicitly, as `native_cli.rs` does.
- The guard's `remove_dir_all` ignores a removal error, so a locked file would leave a temp directory without failing the test; the four commands create no files.
