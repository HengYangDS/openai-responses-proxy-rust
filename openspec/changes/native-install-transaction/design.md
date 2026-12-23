# Design

## Context

`install` is the last lifecycle command without an implementation. The repository already owns
the pieces a transaction needs: `serving::identity` freezes and verifies a payload, `lifecycle`
owns generation selection, command projection, journal records, owned-file writes and manifest
verification, and `serving::control` answers `/healthz` with the release, payload and receipt
identities plus acceptance state. The reference Python product also implements signed asset
admission, a payload transaction and launchd/systemd adapters; its semantics are the baseline,
not its process architecture.

The pre-build survey (`tool-survey "native install transaction signed release asset launchd
systemd watchdog Rust CLI"`, 2026-12-23) found no installed Skill, plugin, native agent CLI or
tool directory that implements this transaction. The closest matches were general GitHub/CLI
helpers and unrelated GUI harnesses. The transaction is therefore built here, reusing the
workspace's existing lifecycle modules rather than adding a parallel implementation.

## Goals / Non-Goals

**Goals:**

- One owner for each fact: `serving` owns payload identity and health; `lifecycle` owns
  transaction state, owned files, generations and supervision; `cli` owns public outcomes.
- Refuse before mutating: signature, checksum, platform, manifest, member and mode checks all
  complete before the first installation write.
- A failed fresh install leaves no service, command, selector or installed record behind; a
  failed upgrade or rollback restores the exact prior selector, command link and native service.
- A crash leaves one canonical journal that `recover` resolves without replaying completed
  effects.

**Non-Goals:**

- Zero-downtime lifecycle handoff during upgrade or rollback.
- Windows supervision or any platform other than `macos-arm64` and `linux-x86_64`.
- A new release package layout or a second release-signing mechanism.
- Adopting or repairing installations written by an earlier product without explicit removal.

## Decisions

```
CLI install ──> artifact::admit ──> transaction::begin ──> deployment::install
                     │                    │                       │
                     │                    ├─ candidate::write     ├─ native ServiceAdapter
                     │                    ├─ command snapshot     ├─ health reader
                     │                    └─ journal records      └─ wait for SERVING
                     │
               ssh-keygen + SHA256SUMS + platform manifest + ustar members
```

### Artifact admission (`lifecycle::artifact`)

- Archive name must be `<product>-<major>.<minor>.<patch>-<platform>.tar.gz`; the sibling
  platform manifest, `SHA256SUMS` and `SHA256SUMS.sig` are required.
- `ssh-keygen -Y find-principals` must yield exactly one principal for the checksums, and
  `ssh-keygen -Y verify -I <principal> -n <release namespace>` must pass. Both run from trusted
  system directories with a 30-second bound.
- `SHA256SUMS` must match the archive and manifest bytes; the platform manifest must have exactly
  the expected keys and agree on product, version, platform, archive name and archive digest.
- The archive is decompressed through trusted `gzip` and parsed as ustar. Directory members are
  ignored; every other member must be a regular file under the single top-level prefix, unique,
  declared by the manifest, mode `0755` for the executable and `0644` otherwise, and digest
  equal. Links and other member types are refused.
- Admission yields immutable bytes and a receipt. Only `macos-arm64` and `linux-x86_64` are
  accepted, and the archive platform must equal the running host platform.

### Candidate (`lifecycle::candidate`)

Validates receipt/version/file-set/mode/digest consistency, builds the installed manifest through
the existing `projection::manifest_for_digests`, writes blobs, manifest and canonical receipt into
`generations/<transaction-id>` with the existing rooted atomic writer, verifies the payload
manifest, and prewarms the exact executable with `--internal-prewarm` (120-second bound).

### Transaction (`lifecycle::transaction::execution`, `completion`)

States: `prepared -> materialized -> activated -> finalized`, with `closed`, `rolled_back` and
`recovery_required` as terminal or recovery states. The journal stays the single durable owner of
transaction identity, prior generation pair, command snapshot digest and owned disposal inventory.

- `begin`: refuse an existing transaction, a downgrade, a same-version replay, an installed record
  without a selector, and a non-empty unverified install root. Write the `prepared` journal.
- `commit_projection`: create the transaction root and rollback directory, snapshot the command
  path, write the journal snapshot digest, materialize the candidate, write the runtime
  configuration, verify the manifest and prewarm.
- `activate`: select the candidate with the prior active generation as predecessor and project the
  command symlink.
- `finalize`: persist the installed release record only after deployment proves SERVING, select
  the retained pair (candidate plus previous generation when it still exists), then prune
  unretained generations through exact owned inventories.
- `rollback`: restore the selector and command from the snapshot, then remove the candidate and
  transaction residue.
- A reverse transition reuses a verified retained generation instead of new bytes, so `rollback`
  shares the same state machine and completion.

### Deployment and supervision (`lifecycle::deployment`, `lifecycle::native`)

`ServiceAdapter` has five operations: install, uninstall, terminate the runtime of one generation,
read the configured executable, and read the service state. Two adapters implement it:

- macOS: a `LaunchAgents/<service-id>.plist` agent with `ProgramArguments [executable,
--internal-watchdog]`, `RunAtLoad`, `KeepAlive`, `ThrottleInterval 5`, session types `Aqua` and
  `Background`, and `HOME` only. Service state comes from `launchctl print`; configuration is read
  through `plutil` and verified against the label, program arguments, environment and executable
  root.
- Linux: `~/.config/systemd/user/<service-id>.service` with `Type=simple`, the watchdog
  executable, `Restart=always`, `RestartSec=3`, and `KillMode=control-group` so stopping the unit
  also stops the listener. State comes from `systemctl --user is-active`.

Deployment stops the current service and terminates the current generation's runtime before
starting the target generation, then waits for `/healthz` to report the expected release,
serving-payload, receipt and manifest identities with `accepting: true` and not draining, from a
process whose executable is the candidate's and whose role is a listener role. Failure before
successful proof triggers candidate supervision cleanup, payload rollback and, for an upgrade,
reinstallation of the prior service.

The watchdog mode runs the listener from the selected generation with the runtime configuration
environment, restarts it with bounded exponential backoff, logs one rotated line per event, and
does not spawn a second listener when the loopback port already answers.

### Recovery

`recover` reads the single journal and applies one deterministic policy: `prepared` closes
without payload effects; `materialized`, `activated` and `recovery_required` stop candidate
supervision and roll back to the prior projection; `finalized` completes retention and pruning;
`rolled_back`, `closed` and `purged` resume exact disposal. Unknown or invalid evidence is
preserved and reported, never guessed away.

## Alternatives

| Option                                                          | Why not                                                                                                                                                                                                  |
| --------------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Port the protocol-v2 zero-downtime handoff into deployment      | It adds listener capture, controller-failure resolution and predecessor proofs to this change; a bounded stop/start upgrade with the same health proof is smaller and is recorded as a product decision. |
| Add `tar` and `flate2` crates                                   | The archive is simple ustar produced by the repository, and trusted `gzip` plus a small checked parser keeps the dependency set and supply chain unchanged.                                              |
| Add a plist crate                                               | The plist is one generated document; rendering it and reading it through the system `plutil` keeps one system owner and no new dependency.                                                               |
| Keep `status` service "unknown"                                 | The installed service and runtime are the product's own evidence; leaving them unknown would make acceptance unprovable.                                                                                 |
| Start a new install implementation beside the lifecycle modules | Duplicates generation, command, journal and owned-file policy that already has one owner.                                                                                                                |

## Risks / Trade-offs

- **Bounded interruption on upgrade and rollback.** The proxy does not serve while the service is
  rebound and the successor is proven. The product decision is recorded in `rust/DECISIONS.md`.
- **Platform commands.** launchd and systemd availability is proved by their own commands; an
  unreachable user domain fails the install before payload mutation.
- **Test seam.** Live launchd/systemd installation cannot run inside ordinary unit tests. The
  adapter is a trait, deployment and transaction are tested against a fake adapter and fake
  runtime reader, and one isolated real macOS install is qualified separately with a temporary
  home, install root and port.
- **Signature material.** Tests that need a real signature generate a throwaway keypair and skip
  when `ssh-keygen` is unavailable; no release private key is read.

## Migration Plan

Existing installations written by earlier releases keep their payload shape checks. The install
path refuses an installed record without a selector and asks for explicit removal, so no earlier
state is silently adopted. The previous "bounded installation" documentation is replaced by the
implemented behaviour; nothing in the wire-visible proxy contract changes.

## Tool Survey

The pre-build survey (`tool-survey "native install transaction signed release asset launchd
systemd watchdog Rust CLI"`, 2026-12-23) found no installed Skill, plugin, native agent CLI or
tool directory that implements this transaction. The closest matches were general GitHub/CLI
helpers and unrelated GUI harnesses. The transaction is therefore built here, reusing the
workspace's existing lifecycle modules rather than adding a parallel implementation.
