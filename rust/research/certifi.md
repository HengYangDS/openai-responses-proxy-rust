# certifi and TLS trust: research for the Rust rewrite

Researched 2026-12-20 against primary sources (docs.rs, crates.io, upstream repositories, Python
and OpenSSL documentation). This file checks ADR-005 (`rust/DECISIONS.md`) against the original's
actual TLS behavior and names the exact crate versions to lock.

## Verdict on ADR-005

ADR-005 replaces `certifi` with "the `rustls` platform verifier" and the TLS/HTTP client stack with
`tokio`, `hyper`, and `rustls` with the platform trust store. The crate choice is confirmed; the
mapping is not equivalent and ADR-005 needs a superseding record before the relay uses it.

- **Confirmed:** `rustls` 0.23.49 with `rustls-platform-verifier` 0.7.1, `hyper` 1.13.1,
  `hyper-util` 0.1.22, `hyper-rustls` 0.27.11, and `tokio` 1.54.2 is the right stack. It gives
  HTTP/1.1 only, no automatic redirects, no environment proxies, and an explicit trust anchor.
- **Trap:** the original deliberately trusts **certifi's bundled Mozilla root set**, not the host's
  trust store. `ssl.create_default_context(cafile=certifi.where())` loads only that file
  (`relay/exchange.py:47-53`); the docstring gives the reason: the shipped native bundle has no
  OpenSSL default trust directory. The platform verifier switches to the OS trust store, which
  changes who is trusted on both macOS and Linux and can fail outright on a Linux host with no CA
  bundle. The Linux verifier has no automatic `webpki-roots` fallback (rustls-platform-verifier
  README, read 2026-12-20).
- **Amendment to record:** keep the platform verifier, and on Linux augment it with the Mozilla
  root set from `webpki-root-certs` 1.0.12 through `Verifier::new_with_extra_roots` so a minimal
  Linux host without `ca-certificates` still verifies as the original did. Record the macOS change
  explicitly: enterprise and user-installed roots become trusted, OS distrust is honoured, and
  revocation checks can run. If the owner wants exact certifi parity on both platforms, the
  alternative is Mozilla roots only (`with_webpki_roots` / `webpki-roots` 1.0.12), at the cost of
  stale roots between releases and no OS distrust or enterprise roots.

## What the original does

All of this is outbound client TLS. The inbound proxy listener and the loopback control plane are
plain HTTP on loopback (`serving/server.py`, `runtime/loopback.py`); the original has no TLS server
and no client certificate.

| Area                    | Original behavior                                                                                                                                                                                              | Evidence                                                                            |
| ----------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ----------------------------------------------------------------------------------- |
| Trust anchor            | certifi's bundled Mozilla CA file only; no system store                                                                                                                                                        | `relay/exchange.py:47-53`, `certifi.where()`                                        |
| Chain and name check    | `PROTOCOL_TLS_CLIENT`, `CERT_REQUIRED`, `check_hostname=True`; OpenSSL matches DNS or IP during the handshake; Python 3.13+ default flags add `VERIFY_X509_STRICT` and `VERIFY_X509_PARTIAL_CHAIN`             | Python `ssl` docs, read 2026-12-20                                                  |
| TLS versions            | Minimum TLS 1.2, maximum TLS 1.3                                                                                                                                                                               | Python `ssl` docs                                                                   |
| ALPN                    | None. `http.client` sends `http/1.1` ALPN only when no context is passed; the original passes its own context, so no ALPN extension is sent                                                                    | Python `http.client` docs                                                           |
| SNI                     | DNS names are sent as SNI; IP literals are matched as IP and no SNI is sent                                                                                                                                    | Python `ssl` docs, CPython `_ssl.c`                                                 |
| Proxies                 | Disabled everywhere by `ProxyHandler({})`; `HTTP_PROXY`/`HTTPS_PROXY`/`ALL_PROXY` are ignored                                                                                                                  | `relay/exchange.py:57-61`, `relay/upstream.py:502-510`, `runtime/loopback.py:27-43` |
| Redirects               | Refused and returned to the client, so credentials are never forwarded to a new host                                                                                                                           | `relay/upstream.py:481-493`                                                         |
| Connection reuse        | Pool: 30 s idle, 8 per address, 32 total; reuse only after a complete body with no announced close; idle socket must be unreadable and have no pending TLS bytes                                               | `relay/connections.py:27-29`, `relay/connections.py:142-155`                        |
| Deadlines               | One exchange deadline (default 900 s) covers DNS, TCP, TLS handshake, write, header read and body read; SSE adds a 240 s per-read idle limit; catalog 30 s                                                     | `relay/upstream.py:152-184`, `relay/upstream.py:187-231`, `runtime/config.py:72-78` |
| Bounded decrypted reads | Every decrypted socket read, including header and chunk framing, is clamped to the remaining deadline and optional idle timeout; SSE reads at most 8192 bytes per call; buffered bodies stop at their byte cap | `relay/upstream.py:187-231`, `relay/upstream.py:589-630`, `relay/sse.py:194-195`    |
| Upstream schemes        | `https` to any DNS name or IP literal; `http` only to loopback                                                                                                                                                 | `relay/addressing.py:22-73`                                                         |

## Chosen crates and versions

Latest stable versions on crates.io, read 2026-12-20:

| Crate                      | Version  | Role                                                                   |
| -------------------------- | -------- | ---------------------------------------------------------------------- |
| `rustls`                   | 0.23.49  | TLS client; 0.24 is dev-only (`0.24.0-dev.4`) and not chosen           |
| `rustls-platform-verifier` | 0.7.1    | Platform trust store plus platform or WebPKI verification              |
| `hyper`                    | 1.13.1   | HTTP/1.1 client                                                        |
| `hyper-util`               | 0.1.22   | Legacy pooled client, `HttpConnector`, timers                          |
| `hyper-rustls`             | 0.27.11  | Connects `hyper` to `rustls`; feature `rustls-platform-verifier`       |
| `tokio`                    | 1.54.2   | Runtime; `net`, `time`, `rt`                                           |
| `rustls-native-certs`      | 0.8.5    | Transitive on Linux via the platform verifier; system bundle discovery |
| `webpki-root-certs`        | 1.0.12   | Mozilla roots as `CertificateDer` for `new_with_extra_roots` on Linux  |
| `tokio-rustls`             | 0.26.6   | Transitive via `hyper-rustls`                                          |
| `aws-lc-rs`                | 1.20.0   | Default `rustls` crypto provider                                       |
| `rustls-webpki`            | 0.103.17 | Verification engine on Linux and for bundled roots; transitive         |

`hyper-rustls` 0.27.11 defaults enable `aws-lc-rs`, `http1`, `logging`, `native-tokio`, and
`tls12`. If the default `native-tokio` feature is unwanted, set `default-features = false` and
enable `aws-lc-rs`, `http1`, `tls12`, `logging`, and `rustls-platform-verifier`. `ring` 0.17.14 is
the alternative crypto provider if the `aws-lc-rs` build requirements (CMake) are a problem.

## Alternatives and why they fall short

### Trust store and verifier

| Option                                                     | Behavior                                                                                                                                                                                                               | Why not the default                                                                                                                                                                                                                                                                       |
| ---------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `rustls-platform-verifier` 0.7.1                           | macOS/iOS: Security.framework, system roots and keychain, revocation yes. Windows: CryptoAPI, revocation yes. Linux: system CA bundle discovered by `rustls-native-certs`, verified by `rustls-webpki`, revocation no. | Chosen. Differs from certifi: OS trust set, OS distrust, enterprise roots; Linux fails if the system store is empty unless extra roots are supplied.                                                                                                                                      |
| `rustls-native-certs` 0.8.5 + `WebPkiServerVerifier`       | Loads the system bundle; `SSL_CERT_FILE` or `SSL_CERT_DIR` overrides the platform store entirely; webpki verifies.                                                                                                     | Same trust-store difference as above, no revocation, and it has no platform-specific name policy on macOS. Strictly less capable than the platform verifier; it is the Linux building block inside it.                                                                                    |
| `webpki-roots` 1.0.12 (or `webpki-root-certs` 1.0.12) only | Compiled-in Mozilla roots, updated only by rebuilding.                                                                                                                                                                 | Closest semantic match to certifi's portable bundle, but no OS distrust, no enterprise roots, no revocation, and root updates require a product release. `webpki-roots` exports parsed `TrustAnchor`s, not `CertificateDer`, so `new_with_extra_roots` takes `webpki-root-certs` instead. |
| `reqwest` 0.13.5 default TLS                               | `rustls` plus `rustls-platform-verifier`, with `system-proxy` enabled by default and HTTP/2 on by default.                                                                                                             | Same trust-store question, plus environment/system proxy use, redirect following, and HTTP/2 where the original has none; see below.                                                                                                                                                      |

### TLS and HTTP integration

| Option                                          | Why not chosen                                                                                                                                                                                                                                                                                                                                                            |
| ----------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `hyper` 1.13.1 + `tokio-rustls` 0.26.6 directly | Works, but hand-builds the pooled connector, TLS handshake plumbing, and `ServerName` handling that `hyper-rustls` 0.27.11 already owns. Keep it only if `hyper-rustls`'s builder cannot express the chosen verifier; `with_tls_config` does express it.                                                                                                                  |
| `hyper-rustls` 0.27.11                          | Chosen. `HttpsConnectorBuilder::with_tls_config` accepts a custom `ClientConfig`, and `enable_http1` leaves ALPN empty, matching the original. Note that `with_platform_verifier` is deprecated since 0.27.7 in favour of `try_with_platform_verifier`, which reports initialization failure instead of panicking.                                                        |
| `reqwest` 0.13.5                                | Higher-level client; defaults include `http2`, `system-proxy` (reads system and environment proxies through `hyper-util`'s `client-proxy`), and redirect following. Every one of those must be turned off to match the original. It also hides the exact per-read deadline control the relay needs. Only worth it if the relay's client logic is otherwise reimplemented. |

## Mapping from certifi/ssl to Rust

| Python                                                           | Rust                                                                                                                                                                           |
| ---------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| `ssl.create_default_context(cafile=certifi.where())`             | `ClientConfig` built with a verifier from `rustls-platform-verifier` 0.7.1 (or `Verifier::new_with_extra_roots` with `webpki-root-certs` on Linux) and `with_no_client_auth()` |
| `check_hostname=True`, `CERT_REQUIRED`                           | rustls always verifies the chain and the `ServerName`; verification cannot be disabled through the safe builder                                                                |
| `http.client.HTTPSConnection`                                    | `hyper` 1.13.1 HTTP/1.1 over `hyper-rustls` `HttpsConnector` with `https_only()`                                                                                               |
| `ProxyHandler({})`                                               | No proxy layer; `hyper` and `hyper-rustls` read no proxy environment variables                                                                                                 |
| `RefuseRedirectHandler`                                          | `hyper` does not follow redirects; return 3xx responses to the client                                                                                                          |
| `_DeadlineReader`, `set_read_timeout`, `read_chunk`, `read_body` | Wrap connect/request/body reads in `tokio::time::timeout`, apply an idle timeout per body frame, and cap accumulated bytes per response                                        |
| `_Resolver` and `_connect`                                       | `HttpConnector` resolves in a thread pool; set `set_connect_timeout` and wrap the whole attempt in the exchange deadline                                                       |
| `connections.Pool`                                               | `hyper-util` legacy pool configured with `pool_idle_timeout` and `pool_max_idle_per_host`; global 32-connection bound has no direct knob                                       |

Recommended verifier construction, in outline:

```rust
let provider = rustls::crypto::aws_lc_rs::default_provider().into();
let verifier = rustls_platform_verifier::Verifier::new_with_extra_roots(
    webpki_root_certs::TLS_SERVER_ROOT_CERTS.iter().cloned(),
    provider,
)?;
let tls = rustls::ClientConfig::builder()
    .dangerous()
    .with_custom_certificate_verifier(std::sync::Arc::new(verifier))
    .with_no_client_auth();
let connector = hyper_rustls::HttpsConnectorBuilder::new()
    .with_tls_config(tls)
    .https_only()
    .enable_http1()
    .wrap_connector(http_connector);
```

The exact builder method for the crypto provider should follow `rustls-platform-verifier` 0.7.1
and `rustls` 0.23.49 APIs as locked; the point is that the verifier is constructed once, its error
is handled rather than unwrapped, and the TLS config has empty ALPN.

## Semantic traps

### 1. Trust store: certifi bundle versus platform store

- **macOS:** the platform verifier uses Security.framework with platform roots and keychain
  certificates (rustls-platform-verifier README). That trusts admin or MDM-installed enterprise
  roots and honours OS distrust; certifi trusts Mozilla roots regardless of OS settings. It also
  performs revocation checks (OCSP/CRL), which the original's OpenSSL client does not.
- **Linux:** the verifier loads the system CA bundle through `rustls-native-certs` and verifies
  with `rustls-webpki`. `rustls-native-certs` 0.8.5 gives `SSL_CERT_FILE` and `SSL_CERT_DIR`
  precedence over the platform store; the original ignores both. If no certificates load and no
  extra roots are given, `Verifier::new` returns an error. Trust is loaded once at startup.
- **Container/minimal Linux:** the original works with no `ca-certificates` package because
  certifi is inside the wheel. The platform verifier does not, unless Mozilla roots are added.
- **Updates:** certifi and the OS store both update on their own cadence; a compiled-in Mozilla set
  only updates when the product is rebuilt.

### 2. Hostname and IP SAN verification

- rustls-webpki checks DNS names only against SAN `dNSName` entries; the subject common name is
  not consulted. IP addresses are checked only against SAN `iPAddress` entries
  (`rustls/webpki` `subject_name/dns_name.rs` and `end_entity.rs`).
- OpenSSL's `X509_check_host` also does not consult the subject by default, and
  `X509_check_ip` uses explicit IP SANs only. So SAN-only is consistent between the two.
- **Wildcards differ:** OpenSSL by default accepts partial wildcards such as `w*.example.com`;
  rustls-webpki rejects partial wildcards, rejects multiple wildcards, requires `*` to be the
  whole leftmost label, and requires at least two labels after `*` (`*.example.com` is valid,
  `*.com` is not).
- **IP literals are real here:** `relay/addressing.py` accepts `<https://`> to IPv4 and IPv6
  literals, so IP SAN verification and SNI suppression are exercised by valid inputs.
- **macOS IP matching:** the Apple backend converts the server name to a string and passes it to
  `SecPolicy::create_ssl`; the source comment says IP addresses are converted to name strings to
  check the leaf certificate. This relies on Apple's matching rules, not webpki's, and needs a
  recorded case.

### 3. SNI

- Python sends SNI for DNS names and not for IP literals (CPython `_ssl.c` configures
  `X509_VERIFY_PARAM_set1_ip` for IP literals).
- rustls behaves the same: `ServerName::DnsName` is sent in SNI, `ServerName::IpAddress` does not
  perform SNI (`rustls-pki-types` docs).
- `hyper-rustls` derives the `ServerName` from the URI host, strips IPv6 brackets, and offers
  `with_server_name_resolver` only for overrides. Do not override it; the original verifies the
  authority named by the client path.

### 4. TLS 1.2 versus TLS 1.3

- Both stacks allow TLS 1.2 and TLS 1.3. Python sets a 1.2 minimum; rustls enables TLS 1.2 through
  the default `tls12` feature and supports 1.3.
- Cipher suites and protocol details are not identical (rustls offers its own AEAD suite set and
  has no renegotiation). For public API endpoints this is not expected to matter, but a recorded
  handshake against a TLS 1.2-only test server should prove it.
- Python 3.13+ defaults include `VERIFY_X509_STRICT` and `VERIFY_X509_PARTIAL_CHAIN`; rustls-webpki
  is RFC 5280-strict. A trust anchor in the system store that is not self-signed may be accepted
  by one and rejected by the other; this is unproven and should be tested if an enterprise root
  matters.

### 5. ALPN and HTTP version

- The original sends **no ALPN extension**: `http.client` adds `http/1.1` ALPN only when no context
  is supplied, and the original supplies its own context. It always speaks HTTP/1.1.
- `hyper-rustls` `enable_http1()` leaves `alpn_protocols` empty (source `connector/builder.rs`),
  which matches. `enable_http2()` sets `["h2", "http/1.1"]`; do not enable it unless HTTP/2 is a
  deliberate, recorded break. `with_tls_config` panics if the supplied config already has ALPN, so
  leave it empty.
- If HTTP/2 were ever enabled, header and streaming semantics differ from HTTP/1.1, including how
  the relay projects SSE and hop-by-hop headers.

### 6. TLS handshake errors versus read errors

- In the original, DNS, TCP, and the TLS handshake happen in `connect()` before any request byte is
  written. A certificate or handshake failure is therefore a pre-send failure and is safe to
  classify as not delivered. After the complete request is sent, a failure in `getresponse()` is
  raised as `UpstreamOutcomeUnknownError` so no caller resends (`relay/upstream.py:36-37`,
  `relay/upstream.py:411-423`).
- The pooled connection retries a send failure once on a new connection only when the request body
  is a buffer; a streaming body is not retried (`relay/upstream.py:350-370`).
- In Rust, `hyper` returns connector errors (DNS, TCP, TLS handshake) before writing the request,
  and body/header errors after writing. The relay must map these phases to the same delivery
  classification. `hyper-util`'s legacy `Builder::retry_canceled_requests` defaults to `true` and
  retries requests disrupted before they start writing on a reused connection; its exact scope
  must be verified against the retry rule, especially for streaming request bodies.

### 7. Timeouts

- Original defaults (`runtime/config.py:72-78`): upstream exchange 900 s
  (`OPENAI_RESPONSES_PROXY_UPSTREAM_TIMEOUT`), SSE idle read 240 s
  (`OPENAI_RESPONSES_PROXY_UPSTREAM_READ_TIMEOUT`), catalog 30 s
  (`OPENAI_RESPONSES_PROXY_CATALOG_TIMEOUT`), request body 30 s.
- One exchange deadline covers DNS resolution, TCP connect, TLS handshake, request write, response
  headers, and the whole body read; retries share it (`relay/upstream.py:152-184`,
  `relay/upstream.py:589-612`). DNS resolution runs on a shared bounded thread pool so one lookup
  cannot hold a caller past its deadline (`relay/upstream.py:66-149`).
- `hyper` 1.13.1's client HTTP/1 builder page documents no timeout methods; response body reads
  have no built-in read timeout. The relay must impose the exchange deadline with
  `tokio::time::timeout` and a per-frame idle timeout on the response body stream.
- `HttpConnector::set_connect_timeout` defaults to `None` and divides the timeout across resolved
  addresses; it does not cover the TLS handshake or DNS resolution beyond what the connector does.
  Set it and still wrap the whole attempt in the exchange deadline.
- Pool defaults differ: `hyper-util` idle timeout is 90 s (original 30 s) and per-host idle count
  is unlimited (original 8 per address, 32 total). Set `pool_idle_timeout(30 s)` and
  `pool_max_idle_per_host(8)`; the 32 total has no direct knob and needs a relay-level wrapper or a
  recorded break.

### 8. Proxy environment and redirects

- The original explicitly builds proxy-free openers; environment proxy variables have no effect,
  and redirects are returned to the client rather than followed.
- `hyper` and `hyper-rustls` read no proxy environment variables and do not follow redirects, so
  they match. `reqwest` 0.13.5 enables `system-proxy` by default and follows redirects; choosing it
  requires turning both off and recording that the defaults were overridden.

### 9. Bounding decrypted HTTP reads

- The original wraps the decrypted stream (`SSLSocket`) in `_DeadlineReader`, so every read,
  including HTTP header parsing and chunked framing, is bounded by the remaining exchange deadline
  and the optional idle timeout. For SSE each read is at most 8192 bytes with a 240 s idle limit
  (`relay/upstream.py:187-231`, `relay/sse.py:194-195`).
- Buffered reads stop at the byte cap: catalog 8 MiB (`CATALOG_MAX_BYTES`), request body 64 MiB
  (`REQUEST_BODY_MAX_BYTES`), SSE buffer 64 MiB (`SSE_BUFFER_MAX_BYTES`); over the cap raises
  `ResponseSizeError` rather than truncating (`relay/upstream.py:614-630`, `runtime/config.py:74-78`).
- In Rust, `hyper` exposes the response body as frames. The relay must count decrypted bytes across
  frames, stop at the same caps, and apply the idle timeout between frames. TLS plaintext buffering
  lives inside rustls rather than on a socket object, so the original's `SSLSocket.pending()` check
  has no direct equivalent; a fully consumed HTTP response should leave no plaintext bytes, and
  any leftover is a protocol error rather than a reuse case.
- Connection reuse: the original returns a connection only after the body was read to the end with
  no announced close, and checks that an idle socket is unreadable before reuse. `hyper-util`'s
  pool only reuses a connection after a complete response; the relay must not drop a response body
  without draining or closing it.

## Still needs a recorded case or test

1. **Trust-anchor decision:** a recorded case or ADR amendment for macOS platform store versus
   certifi's Mozilla set (enterprise root trusted, OS-distrusted root rejected), and for Linux
   with no system bundle using `webpki-root-certs` extra roots.
2. **Linux environment override:** confirm whether `SSL_CERT_FILE`/`SSL_CERT_DIR` should influence
   trust; `rustls-native-certs` currently honours them while the original ignores them.
3. **IP-literal upstream:** an HTTPS request to an IPv4 literal and an IPv6 literal against a test
   server, proving IP SAN verification, no SNI, and correct IPv6 bracket handling on both macOS
   and Linux.
4. **Hostname edge cases:** SAN-only certificate with no matching SAN, partial wildcard
   (`w*.example.com`), and multi-label wildcard, comparing OpenSSL behavior with the platform
   verifier.
5. **TLS 1.2-only server and TLS 1.3 server:** prove both negotiate and that no ALPN extension is
   sent (inspect ClientHello or server-side ALPN).
6. **Error classification:** handshake failure before any request bytes versus connection loss
   after a complete request; prove the first is retryable and the second becomes outcome-unknown
   for buffered and streaming bodies.
7. **Deadlines:** DNS stall, TCP connect stall, TLS handshake stall, header stall, and SSE idle
   read exceeding 240 s; prove each ends at the exchange deadline or idle limit, not later.
8. **Byte caps:** catalog body over 8 MiB, buffered body over its cap, and SSE buffer over 64 MiB
   fail with the same class as `ResponseSizeError`.
9. **Pool behavior:** 30 s idle expiry, 8-per-host cap, 32 total, no reuse after an incomplete
   body, and no reuse when unread bytes remain.
10. **Proxy and redirect:** `HTTPS_PROXY` set in the environment has no effect, and an upstream
    3xx is returned to the client without a second request.

## Sources

Read 2026-12-20:

- Python `ssl` documentation, `create_default_context`, `PROTOCOL_TLS_CLIENT`, `server_hostname`,
  verify flags: <https://docs.python.org/3/library/ssl.html>
- Python `http.client` documentation, ALPN with and without a custom context:
  <https://docs.python.org/3/library/http.client.html>
- CPython `Modules/_ssl.c`, `X509_VERIFY_PARAM_set1_host` and `set1_ip`:
  <https://raw.githubusercontent.com/python/cpython/main/Modules/_ssl.c>
- OpenSSL `X509_check_host` manual:
  <https://raw.githubusercontent.com/openssl/openssl/master/doc/man3/X509_check_host.pod>
- certifi on PyPI (latest 2026.11.20, Mozilla CA bundle, portability rationale):
  <https://pypi.org/project/certifi/>
- rustls 0.23.49 crate docs and crates.io metadata: <https://docs.rs/rustls/0.23.49/rustls/> ,
  <https://crates.io/api/v1/crates/rustls>
- rustls-platform-verifier 0.7.1 docs, README, Apple and Linux sources:
  <https://docs.rs/rustls-platform-verifier/0.7.1/rustls_platform_verifier/> ,
  <https://raw.githubusercontent.com/rustls/rustls-platform-verifier/main/README.md> ,
  <https://raw.githubusercontent.com/rustls/rustls-platform-verifier/main/rustls-platform-verifier/src/verification/apple.rs> ,
  <https://raw.githubusercontent.com/rustls/rustls-platform-verifier/main/rustls-platform-verifier/src/verification/others.rs>
- rustls-native-certs 0.8.5 docs and source:
  <https://docs.rs/rustls-native-certs/0.8.5/rustls_native_certs/> ,
  <https://raw.githubusercontent.com/rustls/rustls-native-certs/main/src/lib.rs>
- webpki-roots 1.0.12 and webpki-root-certs 1.0.12:
  <https://docs.rs/webpki-roots/1.0.12/webpki_roots/> ,
  <https://docs.rs/webpki-root-certs/1.0.12/webpki_root_certs/>
- rustls-webpki DNS and IP name matching:
  <https://raw.githubusercontent.com/rustls/webpki/main/src/subject_name/dns_name.rs>
- rustls-pki-types `ServerName`: <https://docs.rs/rustls-pki-types/latest/rustls_pki_types/enum.ServerName.html>
- hyper-rustls 0.27.11 features, traits, builder and connector sources:
  <https://docs.rs/crate/hyper-rustls/0.27.11/features> ,
  <https://docs.rs/hyper-rustls/0.27.11/hyper_rustls/trait.ConfigBuilderExt.html> ,
  <https://docs.rs/hyper-rustls/0.27.11/hyper_rustls/struct.HttpsConnectorBuilder.html> ,
  <https://docs.rs/hyper-rustls/0.27.11/src/hyper_rustls/connector/builder.rs.html>
- hyper 1.13.1 client HTTP/1 builder:
  <https://docs.rs/hyper/1.13.1/hyper/client/conn/http1/struct.Builder.html>
- hyper-util 0.1.22 legacy client builder and `HttpConnector`:
  <https://docs.rs/hyper-util/0.1.22/hyper_util/client/legacy/struct.Builder.html> ,
  <https://docs.rs/hyper-util/0.1.22/hyper_util/client/legacy/connect/struct.HttpConnector.html>
- reqwest 0.13.5 features and dependencies:
  <https://docs.rs/crate/reqwest/0.13.5/features> ,
  <https://crates.io/api/v1/crates/reqwest/0.13.5/dependencies>
