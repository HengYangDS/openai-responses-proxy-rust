# Tasks

## 1. Signed asset and candidate

- [x] 1.1 Add trusted system-tool resolution and bounded process execution for `ssh-keygen`, `gzip`, `ps`, `kill`, `launchctl`, `plutil` and `systemctl`; verify unit tests reject untrusted paths and timeouts
- [x] 1.2 Add ustar archive parsing that accepts only declared regular files with the expected modes and digests; verify tests refuse links, traversal, duplicates and digest mismatches
- [x] 1.3 Add signed release admission (name, platform, signature principal and namespace, checksums, manifest consistency, receipt) and host platform gate; verify tests refuse unsigned, foreign-platform and inconsistent assets
- [x] 1.4 Add candidate validation, rooted projection writes, manifest and receipt materialization, and bounded prewarm; verify a materialized candidate passes the existing payload manifest check

## 2. Transaction

- [x] 2.1 Implement forward transaction begin/commit/activate/finalize with journal states, command snapshot and owned disposal inventory; verify fresh and upgrade tests leave one active generation and a retained predecessor
- [x] 2.2 Implement rollback, retained-generation reverse transitions and completion cleanup; verify a failed transaction restores the prior selector and command and removes the candidate
- [x] 2.3 Implement `recover` policy for every journal state; verify each state resolves without replaying completed effects and preserves invalid evidence; invalid journal bytes are preserved

## 3. Supervision

- [x] 3.1 Implement the watchdog loop with runtime environment, listener restart, bounded backoff, port probe and rotated log; verify it does not duplicate a listening port and restarts an exited child
- [x] 3.2 Implement the macOS launchd adapter: plist render and verification, domain/service observation, install, uninstall and runtime termination; verify rendering and carrier verification tests
- [x] 3.3 Implement the Linux systemd adapter: unit render and verification, `is-active` state, install, uninstall and runtime termination; verify unit text and configured-executable tests

## 4. Deployment and health

- [x] 4.1 Implement loopback `/healthz` reading and listener process proof from trusted `ps`; verify identity matching and rejection of a foreign pid
- [x] 4.2 Implement fresh and upgrade deployment with stop/start supervision, health wait, candidate cleanup and prior-service restoration; verify success and failure paths with a fake adapter and fake runtime reader

## 5. CLI lifecycle

- [x] 5.1 Implement `install` for fresh, upgrade, unchanged and refused input, returning only admitted outcome shapes; verify app-level cases for invalid paths remain and new cases cover unchanged and refusal; isolated acceptance covers unchanged and refusal
- [x] 5.2 Implement `reload`, `rollback`, `uninstall` and `recover` commands and map failures to their existing codes; verify outcome validation accepts each reported shape
- [x] 5.3 Project service state, runtime identity and listener pids into `status` and `doctor`; verify a healthy installed state reports `running` and an absent state stays `not_installed`; isolated acceptance covers running and the empty-home test covers not_installed

## 6. Evidence and documentation

- [x] 6.1 Record the stop/start upgrade decision and the systemd control-group choice in `rust/DECISIONS.md`; verify the ADR names the replaced boundary
- [x] 6.2 Update `docs/guides/install.md`, `docs/reference/cli.md`, `docs/reference/artifacts.md` and `CHANGELOG.md`; verify docs registry and formatting gates pass
- [x] 6.3 Qualify one isolated real macOS install from a locally signed package with a temporary home, install root and port, then uninstall and verify no service, command or process remains; evidence build/evidence/native-install-live/final-20261223-2325

## 7. Repository acceptance

- [x] 7.1 Run workspace formatting, lint, tests and the repository gates; verify every gate passes on the final head
- [x] 7.2 Run full repository Proof and record the result with the Change; verify proof pass on head d2cc2bc (attestation d4cc076dc9419b3674f39fe24cca290e9f5b98b3829391e90c34ffcc8e1ab7bd)
