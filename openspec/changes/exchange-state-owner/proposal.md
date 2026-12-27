# Proposal

## Why

An upstream exchange is a JSON bag of 21 string-keyed attributes built in `responses_exchange.rs` and read or rewritten through `encoded::get_attr`/`set_attr` lookups in `exchange.rs`, `exchange_retry.rs`, `exchange_recovery.rs`, `relay_stream.rs` and `downstream.rs`. Every field is a `Value`, so each read carries an encoded attribute or type error no product path can produce, and learning what an exchange holds means reading five files. This is architecture review candidate 3.

## What Changes

- Add an `exchange_state` module that owns the typed `Exchange` struct, its `ExchangeRequest`, and its constructor; move `ExchangeRequest` and `build_exchange` out of `responses_exchange.rs`.
- Replace every Exchange attribute lookup with a typed field read or write: request metadata, `attempt_body`, `deadline`, `input_dependencies`, `prompt_cache_key_removed`, and the bounded recovery state (stage counter, used flags, metrics, provider-bound body).
- Drop exchange attributes no code reads (`body`, the unused `target.resource` and `target.url` copies); the exchange keeps the origin, URL, method and headers it already reads.
- Delete the Exchange attribute helpers (`attr`, `set`, `attr_text`, `attr_f64`, `attr_truthy`, `attr_bytes`, `bytes_value`, `get_attr`) from `exchange.rs`; the helpers for protocol tuples and metric maps remain.
- Keep the clone passed to `open_upstream`, the recovery order, logs, telemetry and error classes unchanged.
- Repair the dormant provider-bound degradation path the typed field exposes: the old encoded tuple reader kept the marker count only when it was a JSON object while `prepare_provider_bound_degradation` stored a bare number, so `apply_provider_bound_degradation` always returned false. The typed `Option<(Vec<u8>, i64)>` field restores the Python product's `(bytes, int)` tuple semantics, and a unit test pins the prepare-to-apply transition. This is the one observable behaviour change; no wire or CLI changes.

## Capabilities

### New Capabilities

None; `skip_specs: true` records an internal state-ownership cleanup with no capability change.

### Modified Capabilities

None.

## Impact

- `rust/crates/relay/src/relay.rs`, `exchange_state.rs` (new), `exchange.rs`, `exchange_retry.rs`, `exchange_recovery.rs`, `relay_stream.rs`, `downstream.rs`, `responses.rs`, `responses_exchange.rs`, `encoded.rs` (deleted `set_attr` and `setattr_error`), `tests.rs` (new provider-bound transition test), and this OpenSpec Change.
