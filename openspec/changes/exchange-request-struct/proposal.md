# Proposal

## Why

`responses_exchange::build_exchange` takes eight positional arguments and silences `clippy::too_many_arguments` with `#[expect(...)]`. Its only caller passes all eight values by position, including a `Value` and a `bool` whose meaning is only clear at the definition. After the earlier cleanup this is the workspace's last lint suppression.

## What Changes

- Replace the eight parameters with a `pub(super) struct ExchangeRequest<'a>` carrying the same named fields.
- Build the `Exchange` value from the struct fields, update the one caller to pass named fields, and remove the `#[expect(clippy::too_many_arguments)]`.

## Capabilities

### New Capabilities

None; `skip_specs: true` records an internal refactor with no new capability.

### Modified Capabilities

None.

## Impact

- `rust/crates/relay/src/relay/responses_exchange.rs`, `rust/crates/relay/src/relay/responses.rs`, and this OpenSpec Change.
