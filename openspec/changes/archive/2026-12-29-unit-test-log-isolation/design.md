# Design

## Context

`operational_log::log` redacts one line and appends it to `settings::proxy_log_path()`, then writes it to stderr. `settings::current()` starts from `config::load(&HashMap::new())`, whose `state_dir` uses the process `HOME`; unit tests never call `configure_runtime`, so any relay unit test that reaches a logging path writes to the real home directory. The fixture in `relay/src/relay/tests.rs` (`provider_bound_degradation_swaps_in_the_sanitized_body`) builds a `request_id: 7` exchange against `http://localhost/v1` with a 123-byte body and calls `apply_provider_bound_degradation`, which logs `provider_bound_content_recovery`. Running that test with a temporary `HOME` reproduced the write. The cli listener tests spawn the built binary with `env_clear()` and an isolated `log_dir`; the relay unit-test build is the leaking owner.

## Goals / Non-Goals

**Goals:**

- Relay unit tests never write the user's operational log or pollute test output with operational log lines.
- Product and integration behaviour stays identical.

**Non-Goals:**

- Changing where or how the product writes its log, log rotation, or redaction.
- Adding a test-only log capture facility.

**Survey.** No new module or capability is created; the change is a guard inside the existing logging owner. `tool-survey` was run and showed no installed tool covering an in-repo test-build side-effect guard.

## Decisions

**Guard at `operational_log::log`.** The side effect is owned by `log`; every logging caller (exchange logs, SSE logs, reconnect logs) goes through it. Returning at the top when `cfg!(test)` closes the whole class in one place instead of isolating each test. `cfg!(test)` is true only when the relay crate itself is compiled as a unit-test target; the cli integration tests use the built binary, where it is false. When `serving`, `lifecycle` or `cli` unit tests compile the relay crate as a dependency, `cfg!(test)` is false in relay; none of those unit tests today reaches a logging path.

**No new test.** The guard is one early return with no branching state; the acceptance check is the reproduction command with a temporary `HOME` before and after the change (no `Library/Logs` file after).

## Risks / Trade-offs

- A future unit test that wants to assert operational log content cannot observe it through `log`; such a test would need an explicit capture seam, added when that need exists.
- Integration tests execute real logging through the product binary with an isolated `log_dir`; they do not assert log content. After this guard no test under `cfg(test)` exercises the body of `log`, so a regression inside `log` itself would only be caught by `runtime::bounded_log` tests and manual runs.
