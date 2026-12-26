# Design

## Context

`operational_log::urlsplit_path` parses the path subset the log sanitizer reads and returns `Result<String, ()>`; its one caller, `safe_request_path`, matches `Ok` and turns any error into `"/invalid-path"`. `admission::url_hostname` returns `Result<Option<String>, ()>`, but its only caller, `is_local_client`, calls `.ok().flatten()` and so already treats an error and a missing hostname alike as `None`. `serving::digest::encode_canonical` and its object helper write canonical JSON and return `Result<(), ()>`; the only entry point, `canonical_json`, maps the error to `PayloadDigestError: canonical JSON is not valid UTF-8`.

## Goals / Non-Goals

**Goals:**

- No `Result<_, ()>` remains in the workspace.
- Same accepted inputs and same output text: the path sanitizer still yields `/invalid-path` on malformed URLs, and `canonical_json` still returns the same `PayloadDigestError` message when encoding rejects a marker or number.

**Non-Goals:**

- Changing the URL subset, canonical encoding rules or error text.
- Turning these private helpers into public API or adding a typed error no caller reads.

## Decisions

**`urlsplit_path`.** Return `Option<String>`; the malformed-bracket check returns `None`, and `safe_request_path` uses `let Some(path) = urlsplit_path(value) else { return "/invalid-path".to_string(); }`.

**`url_hostname`.** Return `Option<String>`; the malformed-bracket checks and a missing hostname both yield `None`, and `is_local_client` calls `is_some_and` directly on the result.

**Canonical encoder.** Return `Option<()>` from both functions. Each `Err(())` becomes `None`, `ok_or(())?` becomes `?`, and the `f64` parse failure becomes `.ok()?`. `canonical_json` calls `encode_canonical(&value, &mut out).ok_or_else(|| payload_digest_error("canonical JSON is not valid UTF-8"))?`.

## Risks / Trade-offs

- All three helpers are private to their crate; no external signature changes.
- The error value carried no information, so no diagnostic is lost.
