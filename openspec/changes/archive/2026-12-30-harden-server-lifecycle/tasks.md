# Tasks

- [x] 1. Blocking accept with loopback wake-up in `server_close`, stop check before each keep-alive request, and bounded drain in `serve_forever`.
- [x] 2. Connection slots with `MAX_CONNECTIONS` bound and 503 refusal.
- [x] 3. Tests for slot accounting, refusal and drain; run format, lint, serving tests, `openspec validate --strict` and `ethos lane format --check`.
- [x] 4. Obtain an independent review and resolve its findings; run the full Proof.
- [x] 5. Coalesce listener harness request writes after a Proof run hit `ConnectionReset` on the split write.
