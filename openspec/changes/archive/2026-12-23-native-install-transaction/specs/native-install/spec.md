# native-install Specification

## Purpose

The product installs, upgrades, recovers, reloads, rolls back and uninstalls its own native user
service from signed release assets, proving the serving identity before it records success.

## ADDED Requirements

### Requirement: Signed release admission

The installer SHALL admit a release only when its archive name matches
`<product>-<major>.<minor>.<patch>-<platform>.tar.gz`, its sibling platform manifest,
`SHA256SUMS` and `SHA256SUMS.sig` exist, the checksum manifest carries one authorized principal
in the product release namespace, and the signed digests match the archive and manifest bytes.

#### Scenario: Unsigned release is refused

- **WHEN** the signature verification of `SHA256SUMS` fails or names no unique authorized
  principal
- **THEN** `install` exits with `install_input_invalid` and no file, service, command or selector
  under the installation root changes

#### Scenario: Foreign platform archive is refused

- **WHEN** the archive platform is not the host platform or is not `macos-arm64` or
  `linux-x86_64`
- **THEN** `install` refuses the asset before any installation mutation

### Requirement: Verified archive members

The installer SHALL accept only regular files declared by the platform manifest, inside the
single top-level archive prefix, with the executable at `bin/<command>` mode `0755`, other payload
files mode `0644`, and every digest equal to the signed declaration.

#### Scenario: Mutated member is refused

- **WHEN** any archive member digest differs from the platform manifest
- **THEN** `install` refuses the asset and the installation root keeps its prior state

#### Scenario: Link member is refused

- **WHEN** the archive contains a symbolic link, hard link, or any non-regular member other than a
  directory
- **THEN** `install` refuses the asset

### Requirement: Transactional payload installation

The installer SHALL materialize one immutable payload generation per admitted release, record one
canonical journal, snapshot the command path, and change the selected generation and command only
after the candidate payload, manifest and receipt verify.

#### Scenario: Fresh installation

- **WHEN** a valid signed release is installed where no installation exists
- **THEN** the command reports `installed` with the verified runtime identity, the candidate
  generation becomes active with no predecessor, and the journal is removed after finalization

#### Scenario: Failed activation restores the prior projection

- **WHEN** a fresh or upgrade installation fails before SERVING is proved
- **THEN** the candidate generation and its service are removed, the prior selector and command
  link are restored, and the journal records `rolled_back`

#### Scenario: Same release is unchanged

- **WHEN** the admitted release equals the installed release and the running runtime proves the
  same payload identities
- **THEN** the command reports `unchanged` and performs no payload or service mutation

#### Scenario: Downgrade or replay is refused

- **WHEN** the admitted release is older than the installed release or equal to it while the
  installation is not the verified running one
- **THEN** the command refuses it without starting a transaction

### Requirement: Native user supervision

The installer SHALL install a native user service that runs the product watchdog, and the
watchdog SHALL supervise one listener process from the selected generation with bounded restart
backoff and a rotated event log.

#### Scenario: macOS launch agent

- **WHEN** a release is installed on macOS
- **THEN** the agent plist names the installed watchdog executable, runs at load, keeps alive with
  a five-second throttle, and `launchctl` reports the service running

#### Scenario: Linux user unit

- **WHEN** a release is installed on Linux
- **THEN** the systemd user unit runs the installed watchdog, restarts always, and stopping the
  unit also stops the listener

#### Scenario: Watchdog does not duplicate a listener

- **WHEN** the loopback port already answers while the watchdog runs
- **THEN** the watchdog does not start a second listener

### Requirement: Serving proof before success

The installer SHALL record success only after `/healthz` reports the candidate release, serving
payload digest, receipt digest and manifest digest, `accepting: true`, not draining, from a
process whose executable is the candidate executable and whose role is a listener role.

#### Scenario: Health identity mismatch fails installation

- **WHEN** the service starts but `/healthz` reports another release or payload identity, or does
  not report acceptance within the timeout
- **THEN** the installation fails, candidate supervision and payload are removed, and the prior
  installation is restored

### Requirement: Recovery of interrupted transactions

The product SHALL recover from any journal state without replaying completed effects or guessing
unknown evidence.

#### Scenario: Interrupted materialization is rolled back

- **WHEN** `recover` finds a `materialized`, `activated` or `recovery_required` journal
- **THEN** candidate supervision is stopped, the prior selector and command are restored, the
  candidate generation is removed, and the result reports `rolled_back`

#### Scenario: Finalized transaction is completed

- **WHEN** `recover` finds a `finalized` journal
- **THEN** retention is selected and unretained generations are pruned, and the result reports
  `finalized`

### Requirement: Lifecycle removal and restart

The product SHALL uninstall the native service, terminate its runtime, remove the owned command
link and, with `--purge`, remove the owned payload generations; `reload` SHALL restart the
supervised runtime and report the new process identity.

#### Scenario: Uninstall keeps payload by default

- **WHEN** `uninstall` runs without `--purge`
- **THEN** the service, runtime and command link are removed and the payload generations are
  preserved

#### Scenario: Reload restarts the supervised runtime

- **WHEN** `reload` runs on an installed release
- **THEN** the service restarts and the command reports a new positive listener pid

### Requirement: Rollback to a verified predecessor

The product SHALL roll back to the retained predecessor only when the predecessor payload
verifies and the running successor is proved, and SHALL apply the reverse transition through the
same transaction and health proof.

#### Scenario: Rollback reports both releases

- **WHEN** `rollback --to-release` names the retained predecessor and the reverse transition
  succeeds
- **THEN** the command reports `rolled_back` with the previous and target releases and the target
  runtime identity
