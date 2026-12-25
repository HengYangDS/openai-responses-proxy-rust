# Design

## Context

Errors cross crate boundaries as `Result<T, String>`. A plain error is `"<class>: <message>"`; an encoded error is the JSON value `{"$error": {"type": "<class>", "message": ..., ...}}`. Consumers recover the class from the text before the first colon or from `$error.type` (`downstream::error_label`, `exchange::error_label`) and classify by prefix. The class strings are Python exception names because the product was ported from a Python implementation; the class literals are copied into 43 files with no shared owner.

The class name is observed in four places: the operational log field `exception=<label>`, the `reason` field of an HTTP error payload when no specific reason code applies, CLI problem text, and the `$error.type` field of encoded errors.

## Goals / Non-Goals

**Goals:**

- One closed set of product-native error class names, defined once in `runtime::errors`, used by every producer and classifier.
- One place that knows the `<class>: <message>` text format: labelling, class extraction, class test and message extraction.
- Same classification behavior, messages, status codes, error codes, log fields and CLI output as before, except the class names.

**Non-Goals:**

- Rewording messages that mention Python concepts (`__fspath__`, `codec`, `<urlopen error ...>`, `getaddrinfo()`); those are message text, not class names.
- Renaming encoded value type names such as `NoneType`, `dict` or `PosixPath`; they are type names in messages, not error classes.
- Replacing `Result<T, String>` with a typed error enum; that is a separate transport change.
- Keeping the old class names as aliases; the repository ships a binary product and Git keeps the history.

## Decisions

**Owner.** `runtime::errors` already exists as the product error-description module and `runtime` is the lowest crate. Every other crate already depends on `runtime` directly or through `relay`; `protocol` gains the direct dependency, which introduces no cycle (`relay` depends on `protocol` and `runtime`, and `runtime` depends only on `serde_json`); the architecture test, the README workspace table and `docs/architecture/product.md` now name `runtime` as the base crate and `protocol` as depending on it. The constants live there as `pub const <NAME>: &str = "<Class>"`, and the helpers are:

- `labelled(class, message)` builds `"<class>: <message>"`;
- `class_of(error)` returns `$error.type` for a JSON error, else the text before the first colon, else the whole text (same rule as the current `error_label`);
- `is_class(error, class)` tests that the text starts with `<class>:` ;
- `message_of(error, class)` returns the text after `<class>: `.

**Class map.** Each Python class maps to the product class with the same role:

| Old class                                                           | Product class             |
| ------------------------------------------------------------------- | ------------------------- |
| `ValueError`                                                        | `InvalidValueError`       |
| `TypeError`                                                         | `InvalidTypeError`        |
| `AttributeError`                                                    | `MissingAttributeError`   |
| `IndexError`                                                        | `IndexOutOfRangeError`    |
| `KeyError`                                                          | `MissingKeyError`         |
| `OverflowError`                                                     | `OutOfRangeError`         |
| `OSError` and its errno subclasses                                  | `IoError`                 |
| `BrokenPipeError`, `ConnectionResetError`, `ConnectionAbortedError` | `ClientClosedError`       |
| `RuntimeError`                                                      | `RuntimeStateError`       |
| `TimeoutError`                                                      | `TimedOutError`           |
| `UnicodeDecodeError`, `UnicodeEncodeError`                          | `EncodingError`           |
| `json.JSONDecodeError`                                              | `InvalidJsonError`        |
| `socket.gaierror`                                                   | `NameResolutionError`     |
| `urllib.error.URLError`                                             | `UpstreamTransportError`  |
| `urllib.error.HTTPError`                                            | `UpstreamHttpError`       |
| `http.client.IncompleteRead`                                        | `IncompleteResponseError` |
| `openai_responses_proxy_rust.<module>.<Class>`                      | `<Class>`                 |

The errno subclasses collapse into `IoError` because no consumer distinguishes them: the errno and its text stay in the message and `args`. The three connection classes collapse into `ClientClosedError` because the only consumers treat all three as one client-closed condition. The pending-SSE budget error gets its own `StreamBufferLimitError` so the check no longer matches message text.

**Class checks.** Prefix tests become `errors::is_class(error, errors::<NAME>)`. The `InstallError`, `PayloadDigestError`, `ProjectionRejectedError` and `UpstreamHttpError` prefix strips become `errors::message_of`. The duplicated `error_label` functions call `errors::class_of`. `operational_log::looks_like_exception` keeps the `Error`/`Exception` suffix test and drops the Python-only `BaseException` name.

**Unused tables.** `runtime::errors`'s `PRODUCT_ERROR_CLASSES`, `OS_ERROR_CLASSES`, `encoded_type_name`, `errno_of`, `encoded_int_text`, `os_error_detail` and `failure_summary` have no caller outside their own tests; the Python class lists go away with the rewrite. `marker` stays because `json_value` uses it.

## Risks / Trade-offs

- A consumer outside this repository could match on the old labels in logs or error `reason` values. The repository ships a binary product, the old names are Python vocabulary being removed on the owner's instruction, and no document or public spec names them.
- The `protocol` crate now depends on `runtime`; both are leaf crates with only `serde_json` in common, so build time is unchanged in practice.
