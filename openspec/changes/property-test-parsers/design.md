# Design

## Context

`protocol::protocol::json` decodes JSON bytes and parses JSON characters; `protocol::sse_event_data` splits an SSE event and parses its `data` lines; `relay::sse::pop_event` finds the earliest SSE event boundary; `lifecycle::artifact::archive::parse_checksums` validates `SHA256SUMS`. None has randomized tests.

## Goals / Non-Goals

**Goals:**

- Assert panic freedom on arbitrary bytes for each parser.
- Assert specific invariants: SSE data JSON strings round-trip, frame boundary scan matches a reference scan, valid checksum manifests parse to their entries.

**Non-Goals:**

- Changing any parser behaviour or public surface.
- Replacing existing example tests; proptest cases are added beside them.
- Fuzzing the network or lifecycle transaction layers.

**Survey.** The committee already chose `proptest`; it is the maintained Rust property-testing crate and a dev-dependency only. No alternative was needed.

## Decisions

`proptest = "1"` is declared in `[workspace.dependencies]` and referenced as a dev-dependency by `protocol`, `relay` and `lifecycle`.

The new property modules live in `rust/crates/protocol/src/protocol/properties.rs` and `rust/crates/relay/src/relay/sse/tests.rs` (with `#[cfg(test)] mod tests;` in `sse.rs`), keeping each source file under the 500-line limit. `lifecycle` adds its properties to `artifact/tests.rs`.

Property strategies stay small (byte vectors up to 128 bytes, short strings) so the default 256 cases per property run in well under a second per crate. JSON properties feed characters from the JSON alphabet and generated `serde_json::Value` trees; the SSE frame-boundary strategy biases bytes toward `\r` and `\n` so boundaries occur often; the checksum properties mutate valid manifests and add a duplicate-name case, so both the accepted and the refused branches run. A separate test lowers `SSE_BUFFER_MAX_BYTES` under the settings lock and checks the budget error.

## Risks / Trade-offs

- `proptest` adds transitive dev-dependencies to `Cargo.lock` and compile time for tests; release artifacts are unaffected because dev-dependencies are not built for binary releases.
- A property that only asserts "does not panic" catches crashes, not wrong parsing; the round-trip, generated-node floor and reference-scan properties cover correctness where a cheap reference exists. The mutation properties check the postcondition for accepted inputs rather than asserting that every mutation is refused.
