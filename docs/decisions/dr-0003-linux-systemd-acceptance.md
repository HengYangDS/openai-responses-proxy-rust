---
subject: openai-responses-proxy-rust:decision-0003-linux-systemd-acceptance
role: decision
state: canonical
decision_id: DR-0003
decision_status: accepted
date: 2026-12-24
relations:
  part_of: README.md
  depends_on: dr-0002-native-install-and-upgrade.md
---

# DR-0003: Linux x86_64 systemd Acceptance

## Context

DR-0002 declares Linux systemd user supervision with `KillMode=control-group` and bounded stop/start lifecycle transitions, but the path had only unit and fixture coverage. On 2026-12-24 a dedicated temporary Debian bookworm amd64 OrbStack machine with systemd PID 1 and a lingering user manager ran the locally built x86_64 release binary against locally signed 0.1.0 and 0.1.1 release fixtures in the product release namespace.

On 2026-12-28 a second temporary OrbStack Debian bookworm amd64 machine with systemd PID 1 and a lingering user manager exercised the formal published release chain: the published `v0.3.0` Linux kit installed, the published `v0.3.1` kit upgraded it, and the lifecycle transitions ran against the published artifacts.

## Decision

Record the run as observed acceptance evidence, not a product change. The 0.1.0 installation created the user unit `openai-responses-proxy-rust.watchdog.<hash>.service` with `KillMode=control-group` and `Restart=always`, with the watchdog and listener in one cgroup; a repeated installation returned `unchanged`; a missing asset was refused; an upgrade to 0.1.1, a rollback to 0.1.0 and a reload each produced a new listener pid matching `/healthz`; stopping the user service removed every pid in the cgroup and starting it restored service; a purge uninstall removed the unit, install directory, command link, listener port and process, leaving only `lifecycle.lock` and `watchdog.log` in the state directory, and a status query returned `not_installed`. Local evidence was under `build/evidence/linux-accept/`.

On 2026-12-28 the published `v0.3.0` kit installed on the temporary host, the published `v0.3.1` kit upgraded it, a rollback converged on `0.3.0`, a reload replaced the listener pid matching `/healthz`, stopping the user service removed every process and starting it restored service, and a purge uninstall removed the unit, install directory, command link, listener port and process, leaving only `lifecycle.lock` and `watchdog.log` in the state directory with status `not_installed`. Local evidence is under `build/evidence/linux-accept-0.3.1/`.

## Alternatives Rejected

- **Rely on unit and fixture tests alone:** rejected because the systemd supervision path had no isolated end-to-end run.
- **Treat the local run as formal release proof:** rejected because the binary and fixtures were built and signed locally.

## Consequences and Boundary

Linux x86_64 systemd supervision has an isolated end-to-end acceptance record beyond unit tests. Because the 2026-12-24 run used a locally built binary and locally signed fixtures, it does not prove the formal published release chain or behavior on a real user host. The 2026-12-28 run used the published release chain, but on a temporary virtual machine, so it does not prove behavior on a real user host.

## Evidence and Revisit

The observed steps and unit details of the 2026-12-24 run were recorded on the isolated Debian bookworm amd64 host under `build/evidence/linux-accept/`; the 2026-12-28 published-chain run is recorded under `build/evidence/linux-accept-0.3.1/`. Revisit remains open for a real user host.
