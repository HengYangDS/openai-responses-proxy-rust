# Design

## Context

`artifact::admit` checks the archive name, platform, SSH signature of `SHA256SUMS` against `allowed-signers`, asset digests, the platform manifest and the archive members, then returns an `AdmittedArtifact` with a receipt. Its tests exercise refusal paths using `ssh-keygen` where a signature file is present but invalid. The CLI native tests run the built binary with `HOME`, `OPENAI_RESPONSES_PROXY_RUST_HOME` and `OPENAI_RESPONSES_PROXY_RUST_STATE_HOME` pointed at a temp directory.

## Goals / Non-Goals

**Goals:**

- Prove the admission success path end to end with a real SSH signature produced in the test, and that a signature from an unauthorized key is refused.
- Cover the CLI `doctor --json` and `uninstall --json` responses on an empty home.

**Non-Goals:**

- Running `install` to completion: it hands the service to launchd/systemd, which a test must not touch.
- Generating keys without `ssh-keygen`; the product already requires it and CI images include it.

**Survey.** The test helpers (`tar_entry`, `gzip_tar`, `sha256_bytes`) and the isolated CLI runner already exist in the test modules; no dependency is added.

## Decisions

The admit test creates a key pair with `ssh-keygen -q -t ed25519 -N "" -f key`, writes the public key into an `allowed-signers` line in the product's format (`openai-responses-proxy-rust-release namespaces="openai-responses-proxy-rust-release" ssh-ed25519 ...`), and signs `SHA256SUMS` with `ssh-keygen -Y sign -f key -n openai-responses-proxy-rust-release SHA256SUMS`. The archive holds one executable member built by the existing tar helpers; the platform manifest and `SHA256SUMS` list the archive and manifest digests. The test asserts the returned version, platform, single file, and that `checksum_manifest_sha256` and `trust_anchor_sha256` equal the files' digests. It then signs the same checksum with a second unauthorized key and asserts the error names signature verification.

The CLI tests add `doctor_reports_the_missing_installation_and_fails` (non-zero exit, `ok: false`, `state: not_installed`) and `uninstall_reports_not_installed_for_an_empty_home` (`state: not_installed`, `stopped: 0`).

## Risks / Trade-offs

- `ssh-keygen` must exist on the test host; it is already required by `verify_signature` and the existing admit test runs `ssh-keygen` for the invalid-signature path.
- The admit test writes to a unique temp directory and removes it after.
