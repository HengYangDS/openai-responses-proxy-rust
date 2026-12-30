# Tasks

- [x] 1. Remove crate-root dependency re-exports and rewrite facade paths to direct crate names; add direct `protocol` dependencies where needed.
- [x] 2. Enable `unreachable_pub = "deny"` and narrow every flagged item to `pub(crate)`.
- [x] 3. Run format, lint and workspace tests, `openspec validate --strict` and `ethos lane format --check`.
- [x] 4. Obtain an independent review and resolve its findings; run the full Proof.
