# Design

## Context

The JSON decoder in `protocol::protocol::json` reports a rejection with `Err(())`; no caller reads the error value. `parse_json` and `decode_json_bytes` are public functions in a public module and carry `#[expect(clippy::result_unit_err, ...)]`, and the private `utf8`, `utf16` and `utf32` helpers use the same unit error. Callers either convert the result to `Option` with `.ok()?` or map the error to a product error with `.map_err(|_| ...)`.

## Goals / Non-Goals

**Goals:**

- `parse_json` and `decode_json_bytes` return `Option`, so failure needs no lint exception and callers state the rejection directly.
- No behavior change: the same byte sequences parse or are rejected, and every caller produces the same product error or `None`.

**Non-Goals:**

- Changing the decoder's grammar, limits, encodings or duplicate-key order.
- Adding a typed parse error; no caller distinguishes rejection causes.

## Decisions

**API.** `pub fn parse_json(chars: &[char]) -> Option<JVal>` and `pub fn decode_json_bytes(bytes: &[u8]) -> Option<Vec<char>>`. Private `literal`, `value`, `number`, `hex4`, `string`, `object`, `array`, `utf8`, `utf16` and `utf32` return `Option` as well; `Err(())` becomes `None`, `ok_or(())?` becomes `?`, and `token.parse::<f64>()` becomes `.ok().map(JVal::Float)`.

**Callers.** `telemetry::json_loads`, `replay::projection::finite_loads` and `recovery::json::parse` drop `.ok()?` and use `?` on the `Option`. `protocol.rs` uses `.ok_or_else(invalid_event)?` and `.ok_or_else(invalid_body)?` so the same `ResponseValidationError: invalid_responses_event` and `InvalidValueError: invalid_responses_success_body` errors are returned.

## Risks / Trade-offs

- `Option` loses no information because no caller inspected the error; the public module keeps the same two function names and inputs.
- Any external consumer of the library API would need to adapt to `Option`; the product ships one binary and the workspace is the only consumer.
