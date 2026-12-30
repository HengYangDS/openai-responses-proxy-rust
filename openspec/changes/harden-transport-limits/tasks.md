# Tasks

- [x] 1. Bound request-line and header-line reads, header count and total header deadline in serving, with unit tests for the bounded reader.
- [x] 2. Add `ResponseLease` and return it from `exchange_upstream`, `open_readonly`, `http_error_response` and `open_upstream`; adjust call sites.
- [x] 3. Store relay settings as `Arc<Settings>`.
- [x] 4. Run format, lint, serving and relay tests, `openspec validate --strict` and `ethos lane format --check`.
- [ ] 5. Obtain an independent review and resolve its findings; run the full Proof.
