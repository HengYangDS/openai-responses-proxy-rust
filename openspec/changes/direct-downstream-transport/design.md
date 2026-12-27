# Design

## Context

The serving `Handler` owns the connection and creates a `HandlerTransport` implementing `DownstreamTransport`. Today it registers that transport in a global `Mutex<HashMap<u64, Arc<dyn DownstreamTransport>>>`, puts the id into the encoded handler, and the relay looks it up for every write, header, timeout and body read. When lookup misses, each operation tries encoded attribute calls that cannot succeed. The relay call is synchronous and single-threaded per connection, so the transport can be a borrowed parameter instead of a registry entry.

## Goals / Non-Goals

**Goals:**

- One transport path for response framing, writes, timeouts, request body reads and header lookups.
- Remove the registry and every fallback branch.
- Keep the handler value for request metadata and log paths.

**Non-Goals:**

- Changing the `DownstreamTransport` trait methods.
- Replacing the exchange JSON state with a typed module (candidate 3) or extracting the retry decision (candidate 5).

## Decisions

**Pass the transport by reference.** `relay::relay` takes `&dyn DownstreamTransport`; the serving connection creates the transport on the stack and passes it in. Functions that write downstream or read the body take the same reference; exchange functions that emit a terminal response receive it from `open_upstream`.

**Keep the handler for metadata.** Path, headers, client address and command stay in the handler value because the relay still parses them as encoded values and logs use the path. The transport id attribute and registry are deleted.

**Simplify body admission.** `read_bounded_body` returns the body-or-reason tuple directly instead of wrapping it in a JSON tuple value, since only the relay reads it.

## Risks / Trade-offs

- The transport reference threads through several signatures; the compiler checks every call site.
- Removing the encoded fallback changes error text for callers that constructed a handler without a transport; no product path does that.
