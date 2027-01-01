# Design

## Context

`decode_json_bytes(&[u8]) -> Option<Vec<char>>` detects UTF-8, UTF-16 and UTF-32 from the BOM or NUL pattern, then materializes every code point into a `Vec<char>`. `parse_json(&[char])` and `parse_json_bounded(&[char], budget)` walk that slice. `JVal` strings keep code points (`Vec<u32>`) so lone surrogates survive.

## Goals / Non-Goals

**Goals:**

- Read UTF-8 JSON directly from `&[u8]` without the `Vec<char>` intermediate, keeping the parse-time budget.
- Keep every accepted and rejected input identical to the current decoder plus parser.

**Non-Goals:**

- Replacing `JVal` or `serde_json::Value` with a domain `Value` with native `Bytes`/`$tuple` (separate later Change; the extension point is `JVal`).
- Changing UTF-16/UTF-32 handling.

## Survey

In-place change inside `protocol/src/protocol/json.rs`; `std::str::from_utf8` validates the UTF-8 fast path without allocation. No new dependency.

## Decisions

`json.rs` keeps the parser and entry points; the encoding detection and UTF-16/UTF-32 decoders move to `json/encoding.rs` (re-exporting `decode_json_bytes`), and the parser tests move to `json/tests.rs`, keeping each file under the code-size gate.

The parser source is an internal enum: a `&str` for validated UTF-8 and a `&[char]` for decoded UTF-16/32. Both expose the same cursor operations (`peek`, `bump`, `slice`, `starts_with`) over positions in the source's own unit. Recovery (`recovery/json.rs`) and projection also use the byte entry points. `parse_json_bytes(bytes)` runs the same encoding detection as `decode_json_bytes`: UTF-8 (including the UTF-8 BOM) goes to the `&str` parser after `str::from_utf8`, and UTF-16/UTF-32 still decodes to `Vec<char>` and uses the slice parser. `parse_json_bytes_bounded(bytes, budget)` returns the same `ParseFailure` values as the slice form. The `-Infinity` check uses the source cursor instead of allocating a comparison string, and the existing `parse_json`/`parse_json_bounded` remain as the slice entry points for decoded input and tests.

## Risks / Trade-offs

- A UTF-8 input that is not valid UTF-8 is rejected exactly as before, because `str::from_utf8` rejects the whole input before parsing.
- The parsed `JVal` tree still allocates per-string code points; only the whole-input character buffer is removed. The `$bytes -> Bytes` domain model later removes the rest.
