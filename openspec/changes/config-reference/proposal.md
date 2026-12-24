# Proposal

## Why

Users can set port, log retention, timeout, buffer, watchdog, and recovery values through `OPENAI_RESPONSES_PROXY_RUST_` environment variables, and installation captures the resolved set in an installed runtime configuration. None of it is written down: `docs/reference/cli.md` mentions the prefix but lists no variable, default, range, or path rule.

## What Changes

- Add `docs/reference/configuration.md`: the path roots, every `OPENAI_RESPONSES_PROXY_RUST_` variable with default and accepted range, and how installation and the supervised runtime read the installed runtime configuration.
- Link the page from the documentation index and the reference index.
- Declare the page in the layout gate's closed documentation set.
- Record the addition in `CHANGELOG.md`.

Out of scope: product behavior, configuration code, and release artifacts.

## Capabilities

### New Capabilities

None; `skip_specs: true` records that this documents existing behavior.

### Modified Capabilities

None.

## Impact

- `docs/reference/`, `docs/README.md`, `rust/crates/cli/tests/architecture.rs`, `CHANGELOG.md`, and this OpenSpec Change.
