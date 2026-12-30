# Tasks

- [x] 1. Batch SSE chunk frames in `StreamState` with one flush per upstream chunk and a first-event hook at flush time.
- [x] 2. Borrow events from the receive buffer and the payload `response` object; make protocol SSE helpers take references.
- [x] 3. Run format, lint, protocol and relay tests, `openspec validate --strict` and `ethos lane format --check`.
- [x] 4. Obtain an independent review and resolve its findings; run the full Proof.
