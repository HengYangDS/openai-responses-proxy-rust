# Proposal

## Why

The relay reaches the loopback connection through a JSON handler value carrying a numeric id into a process-global transport registry. Every downstream operation then branches between the registered transport and a fallback that reads `wfile`, `connection` and `rfile` attributes and can only fail with "not callable", because the serving server is the sole construction site and always registers a transport. This is architecture review candidate 2.

## What Changes

- Pass the serving connection's `DownstreamTransport` directly into `relay::relay` and through the relay, exchange retry/recovery, downstream, admission and SSE modules.
- Delete the global transport registry, `HANDLER_TRANSPORT_ATTR`, `register`/`unregister`, and the encoded `wfile`/`connection`/`rfile` fallback branches in downstream framing, request-body reading, header lookup and timeout handling.
- Remove `write_deadline_begin`, whose only work was the fallback check.
- Keep the handler JSON value only for request metadata (client address, headers, path, method) and exchange logging.
- No wire, CLI, or observable runtime behavior changes.

## Capabilities

### New Capabilities

None; `skip_specs: true` records an internal seam cleanup with no capability change.

### Modified Capabilities

None.

## Impact

- `rust/crates/relay/src/relay.rs`, `rust/crates/relay/src/relay/transport.rs`, the relay modules that write downstream or read the request body (`admission`, `downstream`, `exchange_retry`, `exchange_recovery`, `responses`, `responses_exchange`, `relay_stream`, `sse`), `rust/crates/serving/src/serving/server.rs`, and this OpenSpec Change.
