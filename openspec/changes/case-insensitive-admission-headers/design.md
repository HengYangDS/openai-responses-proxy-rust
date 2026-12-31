# Design

## Context

`admission::is_local_client` decides whether a loopback request comes from a local native client. It reads the handler's encoded header dict with `encoded::dict_get_opt(headers, "Host")` and `encoded::contains(headers, name)` for `Origin`, `Sec-Fetch-Site`, `Sec-Fetch-Mode` and `Sec-Fetch-Dest`. Both helpers compare string keys with `==`, while HTTP header names are case-insensitive. The relay already owns a case-folding header lookup in `upstream_handlers::header_value`, which `upstream` re-exports.

## Goals / Non-Goals

**Goals:**

- Header-name matching in the admission check ignores letter case for both the `Host` lookup and the browser-header scan.
- One owner for header-name folding; no second folding rule.
- Header values and loopback host rules behave as before.

**Non-Goals:**

- Changing how request headers are forwarded upstream.
- Changing the refusal payload, status or log line.

## Decisions

**Share the header-name lookup.** `upstream_handlers` gains a private `header_entry(headers, name) -> Option<Value>` that holds the case-folding comparison; `header_value` becomes `header_entry` with its default, and a new `header_present` returns whether `header_entry` found the name. `upstream` re-exports `header_present`. `admission` calls `upstream::header_value(headers, "Host", "")` and `upstream::header_present(headers, name)` for each browser header.

**Alternative rejected:** a local `eq_ignore_ascii_case` scan in `admission.rs`. It would be a second header-name folding rule beside `upstream_handlers::casefold`, and the two could drift.

## Risks / Trade-offs

- `header_entry` reports an error for a non-string header key where the old `contains` and `dict_get_opt` skipped it, and the error depends on entry order. Production headers always have string names: the serving layer builds the handler header map as a plain object from string keys, and upstream response headers are parsed the same way. A malformed fixture dict now returns the existing attribute error instead of being ignored.
