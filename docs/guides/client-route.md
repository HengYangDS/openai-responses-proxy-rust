---
subject: openai-responses-proxy-rust:client-route
role: how-to
state: canonical
relations:
  part_of: README.md
---

# Connect a Client

The installed proxy listens on loopback only, by default `http://127.0.0.1:8792`. A client reaches
its upstream through the listener by naming that upstream inside the request path:

```text
http://127.0.0.1:8792/<scheme>/<authority>/<base path>
```

The client sends its own credential as usual; the proxy forwards it to the named upstream and
stores neither an upstream list nor a credential. Moving to another upstream needs a client base
URL change, not a proxy release.

| Upstream base URL                        | Client base URL through the proxy                            |
| ---------------------------------------- | ------------------------------------------------------------ |
| `https://api.example.com/v1`             | `http://127.0.0.1:8792/https/api.example.com/v1`             |
| `https://gateway.example:8443/openai/v1` | `http://127.0.0.1:8792/https/gateway.example:8443/openai/v1` |
| `http://127.0.0.1:9000/v1`               | `http://127.0.0.1:8792/http/127.0.0.1:9000/v1`               |

Configure the base URL in the client's own control plane. The proxy has no configuration
dependency on any client and does not edit client settings.

## Route rules

- `<scheme>` is `http` or `https`. An `http` upstream is accepted only for the loopback hosts
  `127.0.0.1`, `localhost`, and `::1`.
- The final path segment selects the resource: `responses` for responses traffic and `models` for
  catalog reads. Any other resource is refused.
- Every segment in the upstream path must be URL-safe; empty, `.`, and `..` segments are refused.
- The query string is preserved. The proxy serves `GET /healthz` for installed-state checks;
  `/control/handoff` belongs to the lifecycle controller, not to clients.

## Request projection

Before a request leaves the listener it is projected to a provider-portable Responses form:

- `store` is set to `false`.
- Provider continuation bindings are removed: `previous_response_id`, `conversation`, and
  `prompt_cache_key`.
- `reasoning.encrypted_content` is dropped from `include`.

Continuity therefore comes from the conversation the client sends, not from upstream-stored state.

## Port

The default port is `8792`. A first installation can choose another port:

```sh
openai-responses-proxy-rust install --asset ... --trust-anchor ... --port 8801
```

Once a release is installed, the installed runtime configuration owns the listener port, and
`status`, `doctor`, `reload`, `rollback`, and `uninstall` read that value. The installed runtime
also accepts `OPENAI_RESPONSES_PROXY_RUST_PROXY_PORT`; see [CLI reference](../reference/cli.md) for
the lifecycle commands.

## Verify the listener

`status` reports the installed release, listener state, and runtime identity. For a direct check:

```sh
curl --silent http://127.0.0.1:8792/healthz
```

The answer is JSON carrying the installed release identity and whether the listener is accepting
requests. A refused connection means no listener is running; `status` names the next step.

## Boundary

Windows is not a supported platform. The proxy does not configure or restart clients, and another
Responses client is supported only when its own configuration accepts the loopback base URL.
