# Proposal

## Why

Several Rust doc comments still name Python standard-library functions and signatures (`urllib.parse`, `json.dumps`, `os.path`, `base64.b64decode`, and Python-style default arguments) to describe the product's behavior. A reader of the standalone Rust product should not need to know another language's API to understand these functions.

## What Changes

- Rewrite the remaining Python-reference doc comments in `runtime`, `protocol`, `relay` and `lifecycle` to state the behavior directly in product terms.
- No code, signature or test changes.

## Capabilities

### New Capabilities

None; `skip_specs: true` records a documentation-only change with no capability change.

### Modified Capabilities

None.

## Impact

- The affected Rust source files under `rust/crates/{runtime,protocol,relay,lifecycle}`, and this OpenSpec Change.
