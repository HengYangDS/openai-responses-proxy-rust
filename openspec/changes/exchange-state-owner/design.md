# Design

## Context

`build_exchange` returns `{"$object": "Exchange", "attrs": {...}}`. The relay reads its fields with `encoded::get_attr` and rewrites them with `encoded::set_attr`: 21 keys spread over five modules, each read returning `Value` and a possible encoded attribute or type error. The exchange never leaves the relay process and only the relay constructs it, so the encoded wrapper buys nothing and hides which fields exist and which code owns each recovery flag.

## Goals / Non-Goals

**Goals:**

- One module defines the Exchange state and its initial values.
- Reads and writes are typed fields instead of string keys and `Value` lookups.
- The unused attributes disappear with their construction code.

**Non-Goals:**

- Extracting a pure retry/recovery decision function (candidate 5); the decision order stays where it is.
- Changing what the exchange does on each outcome, its logging, its telemetry, or its clone semantics, except the dormant provider-bound degradation path recorded below.
- Replacing the `Value` handler or the `Target` addressing type.

## Decisions

**Typed `Exchange` struct in `exchange_state.rs`.** Fields are typed by what the relay stores: `method: String`, `url: String`, `origin: String`, `attempt_body: Vec<u8>`, `deadline: f64`, `response_failed_stages: i64`, `used_*: bool`, `*_metrics: Option<Value>`, `provider_bound_body: Option<(Vec<u8>, i64)>`. Inside the private relay module the named fields are the accessors; every key string disappears from the readers. The struct derives `Clone` because `responses.rs` passes a clone to `open_upstream`, as it did with the JSON bag, so recovery mutations made while acquiring response headers still stay on that copy.

**Construction moves with the state.** `ExchangeRequest` and `build_exchange` move from `responses_exchange.rs` into `exchange_state.rs`, which returns `Exchange` directly. `responses_exchange.rs` keeps only catalog relay helpers.

**Only read fields survive.** The bag carried `body` (never read after construction), and a `target` object whose `resource` and `url` were never read; the exchange reads only the origin, and the top-level `url` already holds the target URL. The struct keeps `origin` and `url` and drops the rest.

**Drop the Exchange attribute helpers.** `attr`, `set`, `attr_text`, `attr_f64`, `attr_truthy`, `attr_bytes`, `bytes_value` and the public `get_attr` are deleted. `decode_bytes`, `tuple_pair`, `dict_int` and `dict_bool` stay in `exchange.rs` because protocol results and metric maps are still encoded JSON. `exchange_log` still reads the handler's `path` through `encoded::get_attr`, since the handler remains an encoded value. Nothing else set encoded attributes, so `encoded::set_attr` and `setattr_error` are deleted too.

**Typed provider-bound body activates the designed degradation path.** The old `prepare_provider_bound_degradation` stored `{"$tuple": [bytes, markers]}` with the marker count as a bare number, but `tuple_pair` kept a second element only when it was a JSON object, so `apply_provider_bound_degradation` always returned `Ok(false)`. The Python product stores a `(bytes, int)` tuple. The typed `provider_bound_body: Option<(Vec<u8>, i64)>` field restores that intent: the sanitized body replaces `attempt_body` on the provider-bound retry, and the test `provider_bound_degradation_swaps_in_the_sanitized_body` pins prepare, apply, the cleared field and the second prepare's refusal.

## Risks / Trade-offs

- The change touches the core exchange modules; the compiler checks every field access, and the existing relay tests cover the behaviour.
- Encoded type errors on malformed exchanges disappear; only the relay builds an Exchange, and it always fills the typed fields.
- The diff is mechanical but large; the recovery decisions are left unchanged so candidate 5 can extract them from typed state.
- Activating the provider-bound degradation path is a deliberate behaviour change; the retry path was dead before, is the original design's intent, and is pinned by the new unit test.
