# Design

## Context

Error text is `Result<T, String>`: `"<class>: <message>"` or the JSON value `{"$error": {"type": <class>, "message": ..., "args": ...}}`. The class names are product-native after `clean-python-error-class-names`; the messages still use Python exception wording and Python type names. Six functions compute type names: `relay::encoded::type_name` (with `object_type_name`), `protocol::recovery::deps::type_name`, `serving::identity::type_name`, the private copies in `serving::digest` and `serving::inventory`, and `lifecycle::encoded::type_name`. They map the same values to different strings.

## Goals / Non-Goals

**Goals:**

- One type-name function for encoded values, in the lowest crate that every producer already depends on, with one product vocabulary.
- Product English in every error message that mentions Python concepts or exception phrasing.
- Same error class, failure condition and structured `args` for each error site.

**Non-Goals:**

- Changing the encoded value representation (marker keys, `$repr` and its `mappingproxy` text).
- Renaming the handler object identities in `relay::upstream_handlers`.
- Replacing `Result<T, String>` with a typed error enum.

## Decisions

**Type names.** `runtime::json_value::type_name(&Value) -> String` is the single owner, built from `relay::encoded::type_name` and `object_type_name`, since that version already covers instances and markers. `instance_name` and `instance_name_of` move there too. `relay::encoded`, `protocol::recovery::deps` and `lifecycle::encoded` re-export them; `serving::{identity,digest,inventory}` import `runtime::json_value::type_name` directly.

| Value kind                                                                                    | Old name                      | Product name                  |
| --------------------------------------------------------------------------------------------- | ----------------------------- | ----------------------------- |
| JSON null, `$undefined`                                                                       | `NoneType`                    | `null`                        |
| JSON boolean                                                                                  | `bool`                        | `boolean`                     |
| integer number, `$int`                                                                        | `int`                         | `integer`                     |
| float number, `$num`, `$float`                                                                | `float`                       | `number`                      |
| string, `$utf16`, `$codepoints`                                                               | `str`                         | `string`                      |
| array                                                                                         | `list`                        | `array`                       |
| object, `$dict`, `$object`, `$cycle`                                                          | `dict`                        | `object`                      |
| `$path`                                                                                       | `PosixPath`                   | `path`                        |
| `$tuple`, `$set`, `$bytes`, `$datetime`, `$date`, `$time`, `$timedelta`, `$complex`, `$range` | unchanged                     | unchanged                     |
| `$decimal`, `$fraction`, `$uuid`                                                              | `Decimal`, `Fraction`, `UUID` | `decimal`, `fraction`, `uuid` |
| instance `$object` name, `$repr` inner name                                                   | unchanged                     | unchanged                     |

**Message map.** Each message keeps its class and site; only the wording changes:

| Old message                                                                                   | Product message                                                                        |
| --------------------------------------------------------------------------------------------- | -------------------------------------------------------------------------------------- |
| `'{t}' object is not callable`                                                                | `value of type '{t}' is not callable`                                                  |
| `'{t}' object has no attribute '{a}'`                                                         | `value of type '{t}' has no attribute '{a}'`                                           |
| `'{t}' object has no attribute '{a}' and no __dict__ for setting new attributes`              | `value of type '{t}' has no attribute '{a}' and does not allow setting new attributes` |
| `'{t}' object is not iterable` / `argument of type '{t}' is not iterable`                     | `value of type '{t}' is not iterable`                                                  |
| `'{t}' object is not subscriptable`                                                           | `value of type '{t}' does not support indexing`                                        |
| `object is not iterable`                                                                      | `value is not iterable`                                                                |
| `list index out of range` / `tuple index out of range`                                        | `index out of range` / `tuple index out of range`                                      |
| `unsupported operand for {t}`                                                                 | `value of type '{t}' is not a number`                                                  |
| `a bytes-like object is required, not '{t}'`                                                  | `expected bytes, got a value of type '{t}'`                                            |
| `expected string or bytes-like object, got '{t}'`                                             | `expected a string or bytes, got a value of type '{t}'`                                |
| `dictionary update sequence element #{i} has length {n}; 2 is required`                       | `mapping entry #{i} has length {n}; expected 2`                                        |
| `cannot convert dictionary update sequence element #{i} to a sequence ({t})`                  | `mapping entry #{i} is not a sequence (got {t})`                                       |
| `unhashable type: '{t}'`                                                                      | `value of type '{t}' cannot be used as a mapping key`                                  |
| `unknown url type: {u}` / `unknown url type: '{u}'`                                           | `unsupported URL scheme: {u}` / `unsupported URL scheme: '{u}'`                        |
| `Invalid IPv6 URL`                                                                            | `invalid IPv6 host in URL`                                                             |
| `getaddrinfo() host must not contain null characters`                                         | `host name must not contain null characters`                                           |
| `Invalid value NaN (not a number)`                                                            | `wait duration must not be NaN`                                                        |
| `timestamp out of range for C PyTime_t`                                                       | `wait duration is out of range`                                                        |
| `<urlopen error {r}>`                                                                         | `upstream transport error: {r}`                                                        |
| `'idna' codec can't encode character '{c}' in position {p}: {r}`                              | `host name cannot be IDNA-encoded: character '{c}' at position {p}: {r}`               |
| `'idna' codec can't encode characters in position {a}-{b}: {r}`                               | `host name cannot be IDNA-encoded at positions {a}-{b}: {r}`                           |
| `'utf-8' codec can't decode bytes`                                                            | `payload manifest is not valid UTF-8`                                                  |
| `list indices must be integers or slices, not str`                                            | `expected a mapping of file digests, got a value of type '{t}'`                        |
| `argument should be a str or an os.PathLike object where __fspath__ returns a str, not '{t}'` | `expected a string or path-like value, got a value of type '{t}'`                      |
| `'{a}' is not in the subpath of '{b}'`                                                        | `path '{a}' is not under '{b}'`                                                        |

**Class constants.** `runtime::errors` gains `CONFIGURATION = "ConfigurationError"` and `UNKNOWN = "UnknownError"`; `serving::entrypoint` and `relay::operational_log` use them instead of repeating the literals.

**Encoded `args`.** The `args` payloads stay as they are, including the `"idna"` codec label, because they are structured data for consumers that classify encoded errors rather than user-facing message text.

## Risks / Trade-offs

- Message text is client-visible in CLI output and logs, so any consumer matching the old wording breaks; the repository ships a binary product and Git keeps the history.
- Unifying type names changes the label lifecycle and protocol errors report for `$object` values from `dict` to the instance name, which is more accurate but new.
