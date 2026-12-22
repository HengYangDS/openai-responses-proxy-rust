# psutil replacement research

Status: research complete (2026-12-20). Supersedes the `psutil` row of ADR-005.

Version basis: every version named here was the latest stable release published on crates.io
on or before 2026-06-30. No pre-release, nightly or git dependency is proposed.

Reference original: `reference/openai-responses-proxy/src/openai_responses_proxy`, which pins
`psutil==7.2.2`. Line references below are to that tree.

## 1. What the original uses

`psutil` is imported in exactly two modules:

- `lifecycle/supervision/process.py` — the whole module is a narrow wrapper around
  `psutil.pid_exists`, `psutil.Process`, `psutil.process_iter` and the psutil exception
  hierarchy.
- `lifecycle/owned_files.py:196` — one call: `pid > 2**31 - 1 or psutil.pid_exists(pid)`.

The operations, and where they are reached from:

| psutil operation                                                            | Used by                                                                                                                              | Callers                                                                                                                            |
| --------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------ | ---------------------------------------------------------------------------------------------------------------------------------- |
| `pid_exists(pid)`                                                           | `owned_files.stale_temporary_target`                                                                                                 | temporary-file cleanup during install, uninstall and deployment                                                                    |
| `Process(pid)`                                                              | every function in `process.py`                                                                                                       | see rows below                                                                                                                     |
| `Process.cmdline()`                                                         | `capture_executable`, `process_argv`, `pid_names_executable`, `pids_naming_executable`, `_process_inventory`, `terminate_executable` | install, uninstall, control, deployment apply/handoff, Linux/macOS supervision, native service                                     |
| `Process.exe()`                                                             | `_kernel_executable_matches`, `pid_names_executable`, `terminate_executable`                                                         | same set, when `argv[0]` is not the expected path                                                                                  |
| `Process.create_time()`                                                     | `_created_at`                                                                                                                        | `capture_executable`, `owned_process_exited`, `terminate_owned_process`, `_timed_out_process_is_gone`                              |
| `Process.status()`                                                          | `_status`                                                                                                                            | `owned_process_exited`, `terminate_owned_process`, `terminate_executable`, `_timed_out_process_is_gone`                            |
| `Process.is_running()`                                                      | `_is_running`                                                                                                                        | `owned_process_exited`, `terminate_executable`                                                                                     |
| `Process.terminate()`                                                       | `terminate_owned_process`, `terminate_executable`                                                                                    | lifecycle termination paths                                                                                                        |
| `Process.wait(timeout=...)`                                                 | `terminate_owned_process`, `terminate_executable`                                                                                    | lifecycle termination paths                                                                                                        |
| `process_iter(["pid", "net_connections"])`                                  | `listener_pids`                                                                                                                      | `install.py:59`, `control.py`, `uninstall.py:113`, `deployment/apply.py`, `deployment/handoff.py`, `supervision/native_service.py` |
| `process_iter(["pid"])` + `cmdline()`                                       | `_process_inventory` → `pids_naming_executable`                                                                                      | supervision and handoff discovery                                                                                                  |
| `STATUS_ZOMBIE`, `CONN_LISTEN`                                              | status and listener checks                                                                                                           | as above                                                                                                                           |
| `NoSuchProcess`, `ZombieProcess`, `AccessDenied`, `TimeoutExpired`, `Error` | error narrowing                                                                                                                      | all of the above                                                                                                                   |

Call sites outside `process.py` are `install.py`, `control.py`, `uninstall.py`,
`deployment/apply.py`, `deployment/handoff.py`, `supervision/linux.py`,
`supervision/macos.py`, `supervision/native_service.py` and `serving/roles.py` (the role
flags `--internal-listener`, `--internal-watchdog`, `--internal-handoff-child`,
`--internal-prewarm`).

The original's closed failure vocabulary, produced by `_reason`, `_termination_error` and
`_exit_error`, must survive the port: `access denied`, `deadline expired`,
`invalid native observation`, `no such process`, and `operation failed` /
`operating-system operation failed...` for other cases. The phase names `capture`,
`generation`, `status`, `signal`, `wait` and `timeout observation` are also part of those
messages.

## 2. Decision

`sysinfo` alone does not cover the operations. It has no per-process socket API, its
`Process::start_time()` truncates to whole seconds on both Linux and macOS (the original
compares a 10 ms-resolution Linux value and a microsecond macOS value), its `kill()` sends
`SIGKILL`, its `kill_with()` collapses errno, and its `wait()` has no timeout and no
generation check. The replacement is a composition behind one small internal module:

| Crate       | Version                   | Platforms    | Role                                                                                          |
| ----------- | ------------------------- | ------------ | --------------------------------------------------------------------------------------------- |
| `sysinfo`   | 0.39.5                    | Linux, macOS | process enumeration and facts: `pid`, `cmd`, `exe`, `status`, presence                        |
| `rustix`    | 1.1.4 (`process` feature) | Linux, macOS | `kill_process(Pid, Signal::TERM)` and `test_kill_process(Pid)` with errno preserved; safe API |
| `listeners` | 0.6.0                     | Linux, macOS | listener inventory: PIDs with a `Listen` TCP socket on the requested port                     |
| `procfs`    | 0.18.0                    | Linux only   | raw `/proc/<pid>/stat` start-time ticks, `status.tgid`, and process table enumeration         |
| `libproc`   | 0.14.11                   | macOS only   | `BSDInfo` start time in seconds and microseconds                                              |

All five are safe to call from our crates; their internal `unsafe` is inside dependencies,
which ADR-006 permits (`unsafe_code = "forbid"` applies to our crates). None needs a C
compiler to link. `libproc` does run `bindgen` in its build script on a native macOS build
(see section 3).

Proposed module shape (one crate, one internal module, platform submodules):

- `ProcessError { NoSuchProcess, ZombieProcess, AccessDenied, InvalidObservation, Other }`
  — the exact categories the original's messages depend on.
- `ProcessId(i32)` validated as `1..=i32::MAX` at construction; no `0`, no negative, no
  wrap from `u32`/`usize`.
- `ProcessGeneration` — the platform's raw start token: Linux `(pid, starttime ticks)`,
  macOS `(pid, pbi_start_tvsec, pbi_start_tvusec)`. Not a float epoch.
- `OwnedProcess { pid, executable: PathBuf, generation: ProcessGeneration }` — replaces
  the Python dataclass's `created_at: float`, which existed only to carry psutil's
  `create_time()` result.
- Fact reads (`argv`, `exe`, `status`, `generation`, `exists`) each open a fresh view; no
  long-lived `System` is shared across calls.
- Signal and wait helpers implement the original's generation-aware rules with
  `std::time::Instant` deadlines and a 50 ms poll.

ADR-005 should be amended with a superseding record naming the composition above instead
of "`sysinfo` or native platform interfaces", because `sysinfo` is confirmed as one input
but is insufficient alone. The ADR itself says a research file that finds a trap amends it.

## 3. Alternatives considered

| Candidate                   | Version      | Verdict              | Why it falls short                                                                                                                                                                                                                                                                                                                                |
| --------------------------- | ------------ | -------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `sysinfo` alone             | 0.39.5       | Partial              | No socket or connection API; `start_time()` whole seconds; `kill()` is `SIGKILL`; `kill_with()` returns `Option<bool>` and loses `ESRCH`/`EPERM`; `wait()` blocks without timeout and checks generation only on Linux; `cmd()`/`exe()` keep a previous non-empty value when a refresh fails, and empty cannot distinguish gone, zombie and denied |
| `libc` direct calls         | 0.2.x        | Rejected             | Every call is `unsafe`, forbidden in our crates by ADR-006; also hand-written `proc_pidinfo` unions and `/proc` parsers                                                                                                                                                                                                                           |
| `nix`                       | 0.31.3       | Rejected             | Safe `kill(pid, Option<Signal>)` is adequate, but it is a larger surface than `rustix`, and `rustix` is already in the Linux dependency graph of `procfs` and `listeners`; two signal wrappers would be redundant                                                                                                                                 |
| `rustix`                    | 1.1.4        | Chosen for signals   | Safe `kill_process(pid: Pid, sig: Signal) -> Result<()>` and `test_kill_process(pid: Pid) -> Result<()>`; `Pid` is a non-zero `pid_t` newtype (`Pid::from_raw(i32) -> Option<Pid>`), so PID 0 cannot be passed; errors keep `Errno` (`ESRCH`, `EPERM`)                                                                                            |
| `procfs` alone              | 0.18.0       | Linux half only      | Linux-only; `cmdline()` splits on NUL and drops empties, which does not reproduce psutil's space-separated fallback for overwritten argv; `Stat` parsing is robust and gives raw `starttime` and `Status.tgid`                                                                                                                                    |
| `libproc` alone             | 0.14.11      | macOS half only      | No argv/cmdline function; its `SocketFDInfo` union fields need `unsafe` to read; `pidinfo` returns `Result<T, String>`, losing errno; its `KProcInfo` wrapper omits start time (the raw `BSDInfo` has `pbi_start_tvsec` and `pbi_start_tvusec` as ordinary public fields)                                                                         |
| `libproc` build cost        | 0.14.11      | Accepted with caveat | Its build script invokes `bindgen` with the macOS SDK header on a native macOS host (committed bindings are copied only when the host is not macOS), so macOS builds need `libclang`; a fallback that drops `libproc` and accepts whole-second start time is recorded in section 5.2                                                              |
| `darwin-libproc`            | 0.2.0 (2020) | Rejected             | Stale, minimal documented surface; does not justify a second macOS FFI wrapper                                                                                                                                                                                                                                                                    |
| `listeners`                 | 0.6.0        | Chosen for listeners | `get_all()` returns `Listener { process: Process { pid: u32, .. }, socket: SocketAddr, protocol: Protocol, state: SocketState }`; filter `state == SocketState::Listen && protocol == Protocol::TCP && socket.port() == port`. Linux reads `/proc/<pid>/fd` and `/proc/net/tcp*`; macOS uses `proc_pidinfo`/`proc_pidfdinfo`; no `bindgen`        |
| `netstat2`                  | 0.11.2       | Rejected             | Has a `bindgen` build dependency (needs `libclang` on every platform, including Linux) and a slower release cadence; its PID-to-socket association covers the same need as `listeners` with a heavier build                                                                                                                                       |
| Rust `psutil` crate         | 5.4.0        | Rejected             | README states it is not well maintained and API-unstable; its platform matrix has no `net_connections`/connections on any platform, and macOS lacks `exe`, `cmdline`, `status`, `terminate` and `send_signal`                                                                                                                                     |
| own `/proc` parser + sysctl | —            | Rejected as the base | `/proc/<pid>/stat` has a parenthesis- and space-bearing `comm` field; macOS `KERN_PROCARGS2` and `kinfo_proc` require `unsafe`; parsing them by hand duplicates `procfs`, `sysinfo` and `libproc`                                                                                                                                                 |

`sysinfo` remains necessary on macOS because no other safe crate in the set returns a
process's argv. Using it on both platforms for `cmd`/`exe`/`status` keeps one fact-reading
path; `procfs` and `libproc` are restricted to the generation token (and `tgid` on Linux).

## 4. Mapping psutil to Rust

### 4.1 Operations

| psutil call (original)                                         | Rust call                                                                                                                                                                                                         | Error / edge mapping                                                                                                                                                                                                                        |
| -------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `psutil.pid_exists(pid)` (`owned_files.py:196`)                | Validate `pid` in `1..=i32::MAX`; Linux: `procfs::Process::new(pid)?.status()?.tgid == pid`, fallback to `/proc` entry scan; macOS: `rustix::process::test_kill_process(pid)`                                     | `Err(ESRCH)` → false; `Err(EPERM)` → true; `Ok(())` → true. `pid > i32::MAX` → false before any cast, matching the original's `2**31 - 1` guard. Linux thread ID (`tgid != pid`) → false, matching psutil's `Tgid == pid` rule              |
| `psutil.Process(pid)`                                          | `ProcessId::new(pid)` then the first fact read                                                                                                                                                                    | `0`, negative or above `i32::MAX` rejected before syscall. `NoSuchProcess` when the process is gone; `AccessDenied` when facts are refused; no object constructor side effect                                                               |
| `Process.cmdline()`                                            | `sysinfo` `Process::cmd() -> &[OsString]` after a fresh refresh with `ProcessRefreshKind::nothing().with_cmd(UpdateKind::Always)`; Linux exact parsing can read `/proc/<pid>/cmdline` raw and apply psutil's rule | Empty on zombie → `ZombieProcess` (check `status()` first); empty on a live process → `[]`; permission refusal → `AccessDenied` (disambiguate with `test_kill_process` and `status()`); `OsString` compared as bytes, never lossy-converted |
| `Process.exe()`                                                | `sysinfo` `Process::exe() -> Option<&Path>` after refresh with `with_exe(UpdateKind::Always)`; fallback `procfs` `readlink` on Linux, `libproc::proc_pid::pidpath` on macOS                                       | Gone or zombie → `""`/`None` per original fallback; permission → `AccessDenied`; strip trailing `" (deleted)"` on Linux as psutil does                                                                                                      |
| `Process.create_time()`                                        | Linux: `procfs` `Stat.starttime` (`u64` ticks); macOS: `libproc::pidinfo::<BSDInfo>(pid, 0)` `pbi_start_tvsec` + `pbi_start_tvusec`                                                                               | `libproc` returns `Err(String)`; classify with `test_kill_process` (`ESRCH` → `NoSuchProcess`, `EPERM` → `AccessDenied`) and `sysinfo` presence. Store the raw token, not an epoch float                                                    |
| `Process.status()`                                             | `sysinfo` `Process::status() -> ProcessStatus`; Linux also `procfs` `Stat.state`                                                                                                                                  | `ProcessStatus::Zombie` and Linux `'Z'` → `Zombie`; `ProcessStatus::Dead` and Linux `'X'`/`'x'` → dead (treated as exited); other states → alive                                                                                            |
| `Process.is_running()`                                         | Compare the fresh `ProcessGeneration` with the captured one; zombie is still "running" here, as in psutil, and is handled by the status check                                                                     | Different generation → false (`NoSuchProcess` semantics); gone → false; unreadable → error                                                                                                                                                  |
| `Process.terminate()`                                          | Re-read generation; if same and not zombie, `rustix::process::kill_process(Pid::from_raw(pid)?, Signal::TERM)`                                                                                                    | `ESRCH` → `NoSuchProcess` (callers return true); `EPERM` → `AccessDenied`; never `SIGKILL`; never PID 0                                                                                                                                     |
| `Process.wait(timeout=...)`                                    | Own loop: poll `owned_process_exited` / `is_running` every `min(50 ms, remaining)` against `Instant` deadline                                                                                                     | On timeout, re-check the same generation: gone → true; same generation and zombie → true; otherwise `TimeoutExpired` → "deadline expired". Exit status is not needed and not read                                                           |
| `process_iter(["pid", "net_connections"])` + `net_connections` | `listeners::get_all()`, keep `state == SocketState::Listen && protocol == Protocol::TCP && socket.port() == u16(port)`, collect `process.pid`, sort and deduplicate                                               | `get_all()` error → inventory error ("native listener inventory is unproved"); per-process permission failures are skipped inside `listeners`, matching psutil's `ad_value=None`; port outside `0..=65535` → empty list                     |
| `process_iter(["pid"])` + `cmdline()`                          | `sysinfo` full refresh with `ProcessesToUpdate::All` and `ProcessRefreshKind::nothing().with_cmd(UpdateKind::Always).with_exe(UpdateKind::Always)`, then `cmd()` per process                                      | Skip empty argv and per-process errors, as the original does; a top-level enumeration error → "native process inventory is unproved"                                                                                                        |
| `STATUS_ZOMBIE`, `CONN_LISTEN`                                 | `ProcessStatus::Zombie` / `'Z'`; `SocketState::Listen`                                                                                                                                                            | The original's string values are not exposed to callers; only the boolean outcomes matter                                                                                                                                                   |
| `NoSuchProcess`                                                | `ProcessError::NoSuchProcess`                                                                                                                                                                                     | `capture_executable` → `None`; `owned_process_exited` → true; `pid_names_executable` → "identity is unproved: no such process"; `terminate_*` → true                                                                                        |
| `ZombieProcess`                                                | `ProcessError::ZombieProcess`                                                                                                                                                                                     | `capture_executable` → `None`; `owned_process_exited` → true; `terminate_owned_process` → true before signaling; `pid_names_executable` → identity error ("operation failed")                                                               |
| `AccessDenied`                                                 | `ProcessError::AccessDenied`                                                                                                                                                                                      | Reason text "access denied" in identity, exit, inventory and termination errors; `capture_executable` → `None`                                                                                                                              |
| `TimeoutExpired`                                               | `ProcessError::TimeoutExpired`                                                                                                                                                                                    | Reason text "deadline expired" only in termination                                                                                                                                                                                          |
| `TypeError` (narrowing failures)                               | `ProcessError::InvalidObservation`                                                                                                                                                                                | Reason text "invalid native observation"; Rust's typed API makes the Python runtime type narrowing mostly disappear, but non-UTF-8 argv and malformed `/proc` content still map here                                                        |
| other `OSError`/`psutil.Error`                                 | `ProcessError::Other`                                                                                                                                                                                             | "operation failed" or "operating-system operation failed..."                                                                                                                                                                                |

### 4.2 Function-level behaviour to keep

- `capture_executable` / `wait_for_executable`: match `argv[0]` against the canonical
  expected path, with role membership in `argv[1..]`; if `argv[0]` differs but the role is
  proven, fall back to the kernel executable. Capture the generation at the same time.
  Any error or mismatch → `None`. Poll every 50 ms to a 5 s monotonic deadline.
- `owned_process_exited` / `wait_for_exit`: gone → true; generation differs → true; zombie
  or not running → true; other errors → "native process exit is unproved: ...". Poll to a
  5 s deadline and return false when it expires.
- `terminate_owned_process`: phases in order `capture`, `generation`, `status`, `signal`,
  `wait`; generation mismatch before signaling is an error ("generation: captured identity
  changed; exit is unproved"), not a silent success; zombie → true; after `SIGTERM`, wait to
  the deadline, then resolve a timeout only from the same generation.
- `terminate_executable`: if `argv` does not name the executable: empty argv → return
  `status == Zombie || !is_running`; missing role → false; kernel executable mismatch →
  false; otherwise send `SIGTERM` and wait.
- `listener_pids`: `process_iter` snapshot, per-process failures skipped, `None`
  connections treated as empty, sort unique; top-level failure raises the inventory error.
- `pid_names_executable`: `NoSuchProcess` raises the explicit "no such process" identity
  error; other read errors raise the identity error; a clean mismatch returns false.
- `pids_naming_executable`: full inventory of non-empty argv, skip per-process errors.

## 5. Semantic traps

### 5.1 PID reuse and identity checks

psutil binds a `Process` object to `(pid, create_time)` and compares that pair. The original
goes further and stores the `create_time` float in `OwnedProcess`, then re-reads it before
signaling and while waiting. Rust must keep the same rule with a `ProcessGeneration` token:
capture before anything else, re-read before signaling, and re-read on timeout. A PID alone
is never proof.

`sysinfo`'s own reuse handling cannot replace this: on macOS it compares only
`pbi_start_tvsec` (whole seconds), and on Linux its public `start_time()` is truncated even
though its private raw tick is finer. The generation token must come from `procfs` on Linux
and `libproc` on macOS.

There is an unavoidable time-of-check-to-time-of-use gap between the generation re-read and
`kill_process`; psutil has the same gap. The generation check narrows it to a window that
does not include any user-observable delay.

### 5.2 Start time comparison

- Linux psutil computes `ticks / CLK_TCK + boot_time` (typically 10 ms resolution at
  `HZ=100`). Comparing raw `starttime` ticks is equivalent for identity and avoids
  re-reading `/proc/stat btime`, which can be adjusted after boot or clock changes.
- macOS psutil reads `pbi_start_tvsec` and `pbi_start_tvusec` and adjusts for clock
  updates. Comparing the raw seconds/microseconds pair is stable across clock changes and
  at least as precise.
- `sysinfo` exposes only whole seconds on both platforms. Whole-second comparison accepts
  a same-second PID reuse as the same generation. On Linux the raw ticks are available, so
  there is no reason to accept this. On macOS, same-second reuse requires roughly 100 000
  process creations in under a second because the PID space is 99 998; the practical risk is
  very low, but it is still weaker than the original. If the `libproc` build dependency is
  rejected, this is the one documented compromise, and `terminate_executable`'s argv/exe
  re-check remains as a second guard.
- Do not compare a wall-clock epoch float across processes: `create_time()` values from two
  libraries (psutil and sysinfo) can differ in rounding and clock adjustment. In Rust,
  capture and compare only our own raw token.

### 5.3 Zombie state detection

- Linux: `/proc/<pid>/stat` state `'Z'` is zombie; `'X'`/`'x'` is dead. psutil maps both to
  zombie/dead statuses; the original treats `STATUS_ZOMBIE` and `not is_running()` as
  exited.
- macOS: `kinfo_proc` status `SZOMB` is zombie; `sysinfo` maps `libc::SZOMB` to
  `ProcessStatus::Zombie`.
- A zombie still exists as a PID and still answers `kill(pid, 0)`; it must be detected from
  status, not from existence. `sysinfo`'s `cmd()` is empty for a zombie, which is not by
  itself proof of zombie: an empty argv can also mean a kernel thread, a permission
  refusal, or a failed refresh. Read `status()` first.
- After a timeout in `terminate_owned_process`, only a zombie of the _same generation_
  counts as gone. A different generation is also gone; an unreadable status is an error,
  not a success.
- On Linux, `cmdline()` being empty calls `_raise_if_zombie()` in psutil; the Rust wrapper
  must produce `ZombieProcess` in that case so `pid_names_executable` and
  `terminate_executable` keep their distinct outcomes.

### 5.4 Permission errors when inspecting other processes

psutil distinguishes three outcomes: process gone (`NoSuchProcess`), process is a zombie
(`ZombieProcess`), and the kernel refuses the observation (`AccessDenied`). The original's
messages depend on that distinction: `AccessDenied` becomes "access denied"; a missing
process becomes "no such process" or a true exit.

`sysinfo` collapses these: a failed `cmd` or `exe` refresh leaves the previous value if one
was cached, otherwise leaves it empty/`None`. On a fresh `System` per call the stale-value
case disappears, but empty still conflates:

- gone,
- zombie,
- denied,
- genuinely empty argv (kernel thread).

Disambiguation rule for Rust: read `status()` and the generation first. If the process is
gone, the status read fails with `NotFound` → `NoSuchProcess`. If status is zombie →
`ZombieProcess`. If status is readable and live but argv/exe is empty or `None`, probe with
`rustix::process::test_kill_process(pid)`: `ESRCH` → `NoSuchProcess`, `EPERM` → `AccessDenied`.
If `test_kill_process` succeeds, the process is ours or same-user; on Linux an empty
`/proc/<pid>/cmdline` is then a genuinely empty argv, while on macOS a same-user
`KERN_PROCARGS2` refusal is unusual and should be treated as `AccessDenied` unless a
platform test proves otherwise (section 6).

`listeners` skips a process whose fd list cannot be read, which matches psutil's
`as_dict(ad_value=None)` behaviour in `process_iter`: such a process simply does not appear
in `listener_pids`.

### 5.5 net_connections privileges and Linux/macOS differences

- Linux: psutil reads `/proc/<pid>/fd` for socket inodes and matches them against
  `/proc/net/tcp`, `tcp6`, `udp`, `udp6`. Other users' `/proc/<pid>/fd` gives `EACCES` →
  `AccessDenied`, which `process_iter` converts to `None`. A missing or unreadable net table
  produces `AccessDenied` per process and therefore an empty listener list, not a
  top-level error. `listeners` does the same: it skips unreadable fd directories and
  silently ignores missing `/proc/net/*` tables, returning `Ok` with fewer entries.
- macOS: psutil calls `proc_pidinfo(PROC_PIDLISTFDS)` and then
  `proc_pidfdinfo(PROC_PIDFDSOCKETINFO)` per socket; `EBADF` and `EOPNOTSUPP` are ignored,
  other failures become `AccessDenied`/`ZombieProcess`/`NoSuchProcess` per process.
  `listeners` does the same calls, skips a PID whose fd list fails, and additionally skips
  a listener when `proc_name` fails for its process. That extra skip is the one place
  `listeners` can return fewer PIDs than psutil; it needs a platform test (section 6).
- Only TCP `LISTEN` is counted. psutil requests `kind="inet"`, which includes UDP, but
  UDP sockets never have `status == "LISTEN"`; `listeners` reports UDP as `Unknown` on
  macOS, so the Rust filter must require `Protocol::TCP` and `SocketState::Listen`.
- Both IPv4 and IPv6 sockets are included; match only `socket.port()`, as the original
  matches only `laddr.port`. `listeners` returns `SocketAddr`, whose port is `u16`; a
  configured port outside `0..=65535` matches nothing.
- `listeners` and psutil both scan sequentially with no atomic snapshot: processes can
  start or stop during the scan. The result is "listeners observed during the scan", as in
  the original.

### 5.6 process_iter timing and caching

- psutil's `process_iter` caches `Process` objects in `_pmap`, removes gone PIDs, and
  evicts PIDs detected as reused; `as_dict` catches `AccessDenied` and `ZombieProcess` and
  fills the requested attribute with `None` (default `ad_value`). The original relies on
  that: `listener_pids` receives `None` for inaccessible processes, and
  `_process_inventory` silently skips them.
- The Rust equivalent must create a fresh `System` per inventory or per single-PID fact
  read, refresh it with the narrow `ProcessRefreshKind`, and iterate the resulting map.
  Reusing a long-lived `System` across calls would keep stale `cmd`/`exe` values and
  stale PID entries. `remove_dead_processes = true` only helps within one `System`'s life.
- `ProcessesToUpdate::Some(&[pid])` avoids a full `/proc` scan for single-PID checks;
  `ProcessesToUpdate::All` is for `listener_pids`' inventory peer `pids_naming_executable`.
- The two inventories have different costs: `listeners::get_all()` on Linux builds one
  inode map and reads the net tables once, which is cheaper than psutil's per-process
  `net_connections` re-reads; on macOS both walk all PIDs with `proc_pidinfo`.
- `wait_for_executable` and `wait_for_exit` are 50 ms polls over a 5 s deadline; the scan
  itself is not time-bounded beyond the deadline check after each capture attempt. Keep
  that order.

### 5.7 PID type signedness

- psutil takes a Python `int` and narrows it to `pid_t`; the original explicitly rejects
  `pid > 2**31 - 1` in `owned_files.py` and parses temp-file PIDs with `[1-9][0-9]*`.
- `sysinfo::Pid` is `#[repr(transparent)]` over `libc::pid_t` (`i32`) on Linux and macOS.
  `Pid::from_u32` and `From<usize>` cast with `as`, so a value above `i32::MAX` wraps to a
  negative PID; `Pid::as_u32` wraps back. Never convert an unchecked `u32`/`usize`/`u64`
  into `sysinfo::Pid`.
- `rustix::process::Pid` is a non-zero `i32` newtype; `Pid::from_raw(raw)` returns `None`
  for zero. Validate `1..=i32::MAX` before calling it. `kill(0, ...)` and negative PIDs
  address process groups, which the original refuses to do.
- `std::process::id()` returns `u32`; the same validation applies when comparing with
  `OwnedProcess.pid`.
- A PID parsed from a temporary file name can be arbitrarily long in digits; parse into
  `u64` (or `u128`) and treat overflow or `> i32::MAX` as "writer is dead", which is what
  the original guard does.

### 5.8 Own-process exclusion

The original does not exclude its own PID from `process_iter`, `listener_pids`,
`_process_inventory` or `pid_names_executable`. A lifecycle command that happens to run
from the installed executable would match itself only if its own argv also carried a
private role flag. Do not add an implicit self-exclusion: it would change `listener_pids`
and `pids_naming_executable` results in cases the original treats uniformly. The only
special handling needed is the PID 0/negative boundary above.

### 5.9 Wait and timeout semantics

- psutil `wait(timeout)` uses `pidfd_open` + `poll` on Linux when available, `kqueue` on
  macOS, otherwise `waitpid` with exponential backoff from 0.1 ms to 40 ms. For a
  non-child it cannot reap, so it polls `pid_exists` until the PID disappears and returns
  `None`. For a child it returns an exit code; the original ignores the return value in
  both termination functions.
- psutil's wait is PID-only and does not verify the generation; the original compensates
  by re-checking `create_time()` and status after `TimeoutExpired`.
- `sysinfo::Process::wait()` blocks with no timeout; `kill_and_wait` / `kill_with_and_wait`
  can loop indefinitely. Neither may be used.
- Rust: do not use `waitpid` (the target may be a grandchild or another service's child,
  and `ECHILD` would be the common case). Poll the generation-aware exit predicate with
  `std::time::Instant`, sleeping `min(50 ms, remaining)`. On deadline, run the same-
  generation zombie/gone check once and return the exact original error otherwise.

### 5.10 Kill signal behaviour

- `terminate()` in psutil sends `SIGTERM` only; it never escalates to `SIGKILL`. The
  original calls `terminate()` and no `kill()`.
- `sysinfo::Process::kill()` sends `Signal::Kill` (`SIGKILL`) — wrong signal for this
  product and not used. `kill_with(Signal::Term)` sends the right signal but returns
  `Option<bool>`: `None` for an unsupported signal, `Some(false)` for every failure,
  losing whether the process vanished (`ESRCH`) or was refused (`EPERM`).
- `rustix::process::kill_process(pid, Signal::TERM)` returns `Result<()>`; map
  `io::Errno::ESRCH` to `NoSuchProcess` and `EPERM` to `AccessDenied`. Before signaling,
  re-read the generation (and, in `terminate_executable`, the argv/exe identity) exactly
  as the original does.

### 5.11 Exit code and termination semantics

The product never asks for or reports an exit code. It proves one of: the captured
generation is gone; it is a zombie; it was never the same generation. A signal death and a
normal exit are indistinguishable in the original's observable behaviour, and the Rust
port should keep it that way. `terminate_owned_process` returns `true` on `NoSuchProcess`,
on a generation change, on a pre-existing zombie, and on a successful signal+exit; it
raises on a deadline with a live same-generation process and on any unreadable observation.
`terminate_executable` returns `true` on `NoSuchProcess`; an empty-argv process returns
whether it is zombie/not running rather than raising.

### 5.12 sysinfo refresh cost and API differences across versions

- `sysinfo::System::refresh_processes(ProcessesToUpdate, remove_dead_processes)` refreshes
  memory, CPU, disk usage and `exe` by default (`with_exe(UpdateKind::OnlyIfNotSet)`). On
  Linux the crate's own docs warn that each process refresh opens stat files and that
  refreshing CPU percentages needs two samples. None of that is needed here. Use
  `refresh_processes_specifics(ProcessesToUpdate::All, true, ProcessRefreshKind::nothing()
.with_cmd(UpdateKind::Always).with_exe(UpdateKind::Always))`; status and start time are
  read as part of the basic stat/kinfo read.
- `UpdateKind::{Never, OnlyIfNotSet, Always}` matters: `OnlyIfNotSet` is the default for
  `exe`, and `cmd` with `OnlyIfNotSet` would keep the first observed argv forever.
- The API changed across 0.30: `refresh_process`, `refresh_all` and the `SystemExt` /
  `ProcessExt` traits are gone; `refresh_processes(ProcessesToUpdate, bool)` and
  `refresh_processes_specifics` replace them, `Process::cmd()` returns `&[OsString]`,
  `exe()` returns `Option<&Path>`, `start_time()` returns `u64` seconds, and `kill_with`
  takes `sysinfo::Signal`. Any example written for pre-0.30 does not compile; pin 0.39.5
  in `Cargo.lock` and do not copy older snippets.
- Features: the default feature set includes `network`, but that is interface traffic
  statistics, not sockets. There is no socket feature to enable because the API does not
  exist.

### 5.13 argv, executable path and canonicalization (additional trap)

- `argv_names_executable` compares `realpath(abspath(argv[0]))` with
  `realpath(abspath(expected_path))`. Python's `os.path.realpath` is non-strict: it
  resolves symlinks in the existing prefix and normalizes the rest without requiring the
  final component to exist. `std::fs::canonicalize` is strict and fails on a missing path.
  The Rust port needs a non-strict resolver (canonicalize the longest existing ancestor,
  then append the remainder), and a platform test on macOS `/tmp` → `/private/tmp` and on
  a removed executable.
- A relative `argv[0]` is resolved against the inspecting process's current directory,
  not the target's. That is the original's behaviour and should not be "fixed".
- `cmdline()` on Linux has a setproctitle fallback: if the raw data does not end in NUL,
  psutil splits on spaces; if it ends in NUL but yields one element containing a space, it
  also splits on spaces. `sysinfo` and `procfs::Process::cmdline()` split on NUL only. The
  product's own processes never rewrite argv, so this affects only third-party processes
  and only the inventory match; if exact parity is required, read
  `/proc/<pid>/cmdline` raw and apply the same rule.
- On Linux, psutil strips a trailing `" (deleted)"` from `/proc/<pid>/exe` when the
  unsuffixed path does not exist; `sysinfo` strips the suffix unconditionally. Keep the
  psutil rule if an unlinked executable can still be a valid identity.

## 6. What still needs a recorded case or platform test

Each item below is a claim this research could not settle from source alone. Record one
case per item on the target it concerns, using the original as the reference where the
behaviour is shared.

1. **Linux thread exclusion in `pid_exists`**: a thread ID under `/proc/<tid>` returns
   false; a process leader returns true; a PID above `i32::MAX` returns false without a
   syscall.
2. **macOS `AccessDenied` versus empty argv**: a live same-user process whose argv cannot
   be read (hardened runtime or entitlement), and another user's process, to confirm the
   `test_kill_process` disambiguation yields `AccessDenied` and not `[]`.
3. **macOS `listeners` versus psutil**: a listener owned by another user and a listener
   whose `proc_name` fails, to confirm `listeners::get_all()` does not omit a PID that
   psutil's `net_connections` reports.
4. **macOS start-time precision**: two processes reusing one PID within one second is not
   realistically reproducible; instead, record that `libproc` `BSDInfo` seconds/microseconds
   equal psutil's `create_time()` identity and that a clock change does not change the raw
   token. If `libproc` is dropped, record the accepted whole-second limitation explicitly.
5. **Linux `listeners` with an unreadable `/proc/net/tcp`**: confirm the original and the
   Rust port both return an empty listener list rather than a top-level inventory error.
6. **Zombie handling on both platforms**: an unreaped child in zombie state must produce
   `ZombieProcess` from argv reads, true from `owned_process_exited`, true from
   `terminate_owned_process` without a signal, and true from the timeout resolution.
7. **Timeout path**: a process that ignores `SIGTERM` must produce the exact
   "native process termination wait: deadline expired; exit is unproved" error after 5 s,
   and a process that exits just after the deadline must not be reported as success.
8. **Generation mismatch**: a captured `OwnedProcess` whose PID is now a different process
   must raise "generation: captured identity changed; exit is unproved" and must not send
   a signal.
9. **Non-strict realpath**: missing executable, symlinked executable and macOS `/tmp` path
   must compare equal to the original's `realpath(abspath(...))`.
10. **`sysinfo` refresh**: measure one full inventory on a busy Linux host and macOS host
    to confirm the narrow refresh reads only the needed fields and that a fresh `System`
    per call does not retain a dead PID.
11. **libproc build**: a clean native macOS build of the workspace with `libclang` present
    and absent, to confirm the bindgen requirement and decide whether the fallback is
    needed.

## 7. Primary sources

- psutil 7.2.2 source (`release-7.2.2`): `psutil/__init__.py` (`Process.__init__`,
  `_send_signal`, `is_running`, `process_iter`, `as_dict`), `psutil/_pslinux.py`
  (`pid_exists`, `create_time`, `status`, `cmdline`, `exe`, `net_connections`),
  `psutil/_psposix.py` (`wait_pid_posix`, `wait_pid_pidfd_open`), `psutil/_psosx.py` and
  the macOS C extension (`proc_pidinfo`, `proc_pidfdinfo`, `KERN_PROCARGS2`).
- `sysinfo` 0.39.5 source (`src/common/system.rs`, `src/unix/linux/process.rs`,
  `src/unix/apple/macos/process.rs`) and docs.rs 0.39.5.
- `rustix` 1.1.4 docs.rs: `process::kill_process`, `process::test_kill_process`,
  `process::Pid`.
- `listeners` 0.6.0 docs.rs and source (`Listener`, `Process`, `Protocol`, `SocketState`;
  Linux `/proc` and macOS `proc_pidinfo` implementations).
- `procfs` 0.18.0 source (`src/process/mod.rs`, `procfs-core/src/process/stat.rs`,
  `procfs-core/src/process/status.rs`, `procfs-core/src/lib.rs`).
- `libproc` 0.14.11 docs.rs (`bsd_info::BSDInfo`, `proc_pid::pidinfo`) and repository
  build script.
- `netstat2` 0.11.2 docs.rs and crate metadata; `psutil` 5.4.0 README and platform matrix;
  `darwin-libproc` 0.2.0 crate metadata.
