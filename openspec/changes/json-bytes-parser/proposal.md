# Proposal

## Why

Every JSON reader first decodes the body into `Vec<char>`, four bytes per code point, before parsing it into `JVal`. A 16 MiB ASCII request therefore holds a 64 MiB character buffer on top of the parsed tree (guard-request-expansion design, risk note). Committee P2 asks for a JSON parser that reads `&[u8]` directly.

## What Changes

- Add `parse_json_bytes` and `parse_json_bytes_bounded` in `protocol/src/protocol/json.rs`, parsing UTF-8 input directly from `&[u8]` with the existing encoding detection, limits, duplicate-key order and parse-time budget. UTF-16/UTF-32 input keeps the existing decode-then-parse path.
- Route the product callers (recovery and replay projection, SSE/response body parsing, properties test helper, relay telemetry) through the byte entry points.
- Keep `parse_json(&[char])` and `decode_json_bytes` only where the UTF-16/32 fallback and existing tests still use them.

## Capabilities

### New Capabilities

None; `skip_specs: true`.

### Modified Capabilities

None.

## Impact

- `rust/crates/protocol/src/protocol/json.rs`, `rust/crates/protocol/src/protocol/json/encoding.rs`, `rust/crates/protocol/src/protocol/json/tests.rs`, `rust/crates/protocol/src/protocol.rs`, `rust/crates/protocol/src/replay/projection.rs`, `rust/crates/protocol/src/recovery/json.rs`, `rust/crates/protocol/src/protocol/properties.rs`, `rust/crates/relay/src/relay/telemetry.rs`.
- Internal Rust API only; JSON acceptance and rejection behavior is unchanged.
