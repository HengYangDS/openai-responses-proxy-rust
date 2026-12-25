# Proposal

## Why

The product's error classes are now product-native, but many error messages and the type names embedded in them still carry Python vocabulary: `'int' object has no attribute 'get'`, `'str' object is not iterable`, `dictionary update sequence element #0 has length 1; 2 is required`, `<urlopen error ...>`, `getaddrinfo() host must not contain null characters`, `timestamp out of range for C PyTime_t`, `'idna' codec can't encode character`, `'utf-8' codec can't decode bytes`, `os.PathLike` and `__fspath__`, `Invalid IPv6 URL`, `list indices must be integers or slices, not str`. The type names (`NoneType`, `dict`, `str`, `int`, `float`, `bool`, `PosixPath`) are also computed by six separate functions that disagree with each other.

These strings reach CLI problem text, operational logs and encoded error messages. They are inherited Python wording, not product language, and the duplicated type-name functions give the same value different names in different crates.

## What Changes

- Define one `value_type_name` for encoded and JSON values in `runtime::json_value`, with product vocabulary (`null`, `boolean`, `integer`, `number`, `string`, `array`, `object`, `path`, and the encoded marker names `tuple`, `set`, `bytes`, `datetime`, `date`, `time`, `timedelta`, `decimal`, `fraction`, `uuid`, `complex`, `range`). Move `instance_name` / `instance_name_of` there and delete the six crate-local `type_name` copies.
- Reword every Python-style error message into product English while keeping the same error class, failure condition and structured `args` payloads.
- Add the remaining literal error class names (`ConfigurationError`, `UnknownError`) to `runtime::errors` and use them from their producers.

Breaking change: message text and type names in messages change. Out of scope: encoded marker names (`$dict`, `$repr` and its `mappingproxy` repr), the handler object class names in `relay::upstream_handlers`, and historical records.

## Capabilities

### New Capabilities

None; `skip_specs: true` records an internal wording change with no new capability.

### Modified Capabilities

None.

## Impact

- `rust/crates/runtime`, `rust/crates/protocol`, `rust/crates/relay`, `rust/crates/serving`, `rust/crates/lifecycle`, `CHANGELOG.md`, and this OpenSpec Change.
