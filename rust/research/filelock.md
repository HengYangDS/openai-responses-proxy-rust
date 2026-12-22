# File locking for the lifecycle writer lock

Status: research complete; decision proposed for ADR-005.
Date: 2026-12-20.
Scope: the Python original's single lifecycle writer lock (`filelock` 4.7.0) and its Rust replacement.

## Decision

Use the Rust standard library only: `std::fs::File::try_lock`, `File::unlock`, and
`std::fs::TryLockError`. These APIs were stabilized in Rust 1.89.0 (2025-08-07) and are present in
the workspace toolchain, Rust 1.100.0 (`rust-version = "1.100"`, edition 2024). On Unix, including
both supported targets (`linux-x86_64` and `macos-arm64`), `std` implements them with
`flock(2)` (`LOCK_EX | LOCK_NB` and `LOCK_UN`), the same mechanism as the Python original's
`filelock` `UnixFileLock`.

No crate is needed for locking. One small crate is proposed only for the two open flags that
`std::fs::OpenOptions` does not expose: `libc = "0.2.192"` (latest stable, released 2026-12-20)
for `O_NOFOLLOW` and `O_NONBLOCK`. The alternative is two `cfg`-selected integer constants for the
two supported targets; `libc` is clearer and adds no `unsafe` to this workspace.

This supersedes the candidate names in ADR-005: `fs2` is unmaintained, and `fd-lock` wraps a
`rustix` dependency around functionality that `std` now provides. ADR-005 should be amended with a
superseding record naming `std::fs::File::try_lock` and the optional `libc` dependency.

## What the Python original does

Read from
`reference/openai-responses-proxy/src/openai_responses_proxy/cli/application.py` (lines 67–86,
161–200), `lifecycle/context.py` (line 121), `runtime/config.py` (`state_dir`), `errors.py`, and
`cli/outcome.py`.

- Lock path: `_lifecycle_lock_path` returns `Path(ctx.log_dir, "lifecycle.lock")`. `log_dir` is
  `config.state_dir()`: `OPENAI_RESPONSES_PROXY_STATE_HOME` when set, otherwise
  `~/Library/Logs/openai-responses-proxy` on macOS and
  `${XDG_STATE_HOME:-~/.local/state}/openai-responses-proxy` on Linux. The state root is separate
  from the install data root so that taking the lock never writes inside the installed payload.
- Acquisition: `_acquire_lifecycle_lock` constructs
  `FileLock(lock_path, timeout=0, fallback_to_soft=False, preserve_lock_file=True)` and calls
  `lock.acquire()`.
- Errors: `filelock.Timeout` becomes `InstallError("lifecycle mutation is already in progress")`;
  `OSError` becomes `InstallError("lifecycle mutation lock is unavailable")`. `InstallError` has
  code `lifecycle_error`, next command `openai-responses-proxy doctor`, and `Failure.exit_code` is 2. (`filelock.Timeout` subclasses `TimeoutError`, which subclasses `OSError`; `Timeout` is caught
  first.)
- Release: `lock.release()` in `finally`, after the command body returns or raises.
- Callers: `dispatch` acquires the lock for the five mutating commands (`install`, `uninstall`,
  `recover`, `reload`, `rollback`) and not for `status` or `doctor`. `runtime_context.create` runs
  before the lock, so configuration and port validation errors surface before any lock error.

### filelock 4.7.0 behavior behind those settings

Verified against the filelock 4.7.0 API documentation, changelog, and `main` source on
2026-12-20:

- `UnixFileLock` locks with `fcntl.flock(fd, LOCK_EX | LOCK_NB)`. It treats `EACCES`, `EAGAIN`,
  and `EWOULDBLOCK` as contention and raises `Timeout`; any other `OSError` propagates.
- `timeout=0` makes exactly one non-blocking attempt: after the first failure the deadline check
  `0 <= timeout <= elapsed` is already true and `Timeout` is raised.
- Before the first attempt, `_poll_until_acquired` calls `ensure_directory_exists(lock_path)`,
  which is `Path(filename).parent.mkdir(parents=True, exist_ok=True)` (no explicit mode, so 0o777
  filtered by the umask). A missing state directory is therefore created by the lock acquisition.
- The lock file is opened with `O_RDWR | O_NONBLOCK` plus `O_NOFOLLOW` where available. Creation
  uses `O_CREAT | O_EXCL` with mode `0o666` filtered by the umask (no `mode=` was passed; explicit
  modes are applied later with `fchmod`). An existing file is opened without `O_TRUNC` (4.2.5:
  "no longer truncates a file it did not create"). A symlink at the lock path fails with `ELOOP`
  (4.3.3). Python sets `O_CLOEXEC` on descriptors by default (PEP 446).
- `fallback_to_soft=False` and `preserve_lock_file=True` both disable the `ENOSYS` soft-lock
  fallback. On a filesystem without `flock`, `flock`'s `ENOSYS` propagates as `OSError`, which the
  caller maps to "lifecycle mutation lock is unavailable". No existence-marker or PID file is ever
  written.
- Release calls `flock(fd, LOCK_UN)` and closes the descriptor. The lock file stays in place on
  Unix so every waiter shares one inode; `preserve_lock_file=True` also suppresses the Windows
  unlink. The file is never removed.

## Alternatives compared

Versions and dates read from crates.io, docs.rs, PyPI, and the GitHub API on 2026-12-20.

| Candidate                                          | Latest stable (date)             | Mechanism                                                                    | Why it is not chosen                                                                                                                                                                                                                                                                      |
| -------------------------------------------------- | -------------------------------- | ---------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `std::fs::File::try_lock` (Rust 1.100.0 toolchain) | Stable since 1.89.0 (2025-08-07) | `flock(LOCK_EX\|LOCK_NB)` on Linux and Apple targets; `LOCK_UN` for `unlock` | Chosen. Zero dependencies, safe under `unsafe_code = "forbid"`, same syscall as Python. It leaves parent creation, open flags, symlink refusal, EINTR retry, and non-removal to a thin wrapper (all listed below).                                                                        |
| `fs2`                                              | 0.4.3 (2018-01-06)               | `flock` via `libc` on Unix, `LockFileEx` on Windows                          | Unmaintained: last release and last commit are both 2018-01-06, 24 open issues, depends on `libc ^0.2.30` and `winapi ^0.3`. Returns plain `io::Result`, so contention is an `ErrorKind` check. Adds nothing over `std`.                                                                  |
| `fs4`                                              | 1.1.1 (2026-12-02)               | `rustix::fs::flock` on Unix, Windows APIs on Windows                         | Actively maintained fork of `fs2` (repo pushed 2026-12-02). Adds `rustix 1`, its own `TryLockError` mirroring `std`'s (added in 1.1.0), allocation helpers, and async runtime features (`tokio`, `async-std`, `smol`), none of which this synchronous CLI lock uses. MSRV 1.75.           |
| `fd-lock`                                          | 4.0.4 (2025-03-10)               | `rustix 1.0` on Unix, `windows-sys` on Windows; RAII `RwLock<File>`          | Requires the caller to open the file (no parent creation, no symlink guard) and takes `&mut self` for `try_write`. Returns `io::Error` with `ErrorKind::WouldBlock` or `Interrupted`. Guard drop unlocks without surfacing errors. Pulls in `rustix` for a syscall `std` already exposes. |
| `rustix::fs::flock`                                | `rustix` 1.1.6 (2026-10-27)      | Safe wrapper over `flock`                                                    | Lower-level than needed: no file opening, no RAII guard, no typed `TryLockError`; adds `rustix`, `bitflags`, and `linux-raw-sys`. Useful only if a future need requires syscalls `std` lacks.                                                                                             |
| Python `filelock` (reference only)                 | 4.7.0 (2026-12-18)               | `fcntl.flock`                                                                | The behavior being matched, not a Rust option.                                                                                                                                                                                                                                            |

## Behavior mapping

The lock is acquired at the CLI dispatch boundary for the same five mutating commands. The
`LifecycleLock` guard should hold the open `File` and expose an explicit `release()` plus `Drop`.

| Python original (filelock 4.7.0)                                                                                           | Rust replacement                                                                                                                                                                                         | Public result                                                                                                            |
| -------------------------------------------------------------------------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------ |
| `Path(ctx.log_dir, "lifecycle.lock")`                                                                                      | Same path, computed from the installation context                                                                                                                                                        | One lock per installation state root                                                                                     |
| `ensure_directory_exists` → `parent.mkdir(parents=True, exist_ok=True)`                                                    | `std::fs::create_dir_all(parent)` before opening                                                                                                                                                         | Failure maps to "lifecycle mutation lock is unavailable"                                                                 |
| `os.open(path, O_RDWR \| O_NONBLOCK \| O_NOFOLLOW \| O_CREAT \| O_EXCL, 0o666 & ~umask)`, retry existing without `O_TRUNC` | `OpenOptions::new().read(true).write(true).create(true).truncate(false).custom_flags(libc::O_NOFOLLOW \| libc::O_NONBLOCK).open(path)`; `std` uses mode 0o666 filtered by the umask and sets `O_CLOEXEC` | Open error maps to "lifecycle mutation lock is unavailable"                                                              |
| `flock(fd, LOCK_EX \| LOCK_NB)` once (`timeout=0`)                                                                         | `file.try_lock()` once                                                                                                                                                                                   | —                                                                                                                        |
| `Timeout` (contention: `EACCES`, `EAGAIN`, `EWOULDBLOCK`)                                                                  | `Err(TryLockError::WouldBlock)`; optionally also `TryLockError::Error(e)` with `e.raw_os_error() == Some(EACCES)` to match filelock's `_CONTENTION_ERRNOS`                                               | `InstallError` "lifecycle mutation is already in progress", code `lifecycle_error`, exit 2, next `doctor`                |
| `EINTR` retried by Python (PEP 475)                                                                                        | Retry `try_lock()` while `ErrorKind::Interrupted`                                                                                                                                                        | —                                                                                                                        |
| Any other `OSError` from `flock` (`ENOSYS`, `ENOLCK`, `ENOTSUP`, `EIO`, ...)                                               | `Err(TryLockError::Error(e))` for anything else                                                                                                                                                          | `InstallError` "lifecycle mutation lock is unavailable", code `lifecycle_error`, exit 2, next `doctor`; no soft fallback |
| `fallback_to_soft=False`, `preserve_lock_file=True`                                                                        | No fallback code at all; never create a marker or PID file                                                                                                                                               | Same as above                                                                                                            |
| `lock.release()` in `finally`: `flock(LOCK_UN)`, close, keep file                                                          | `file.unlock()` then drop (close), or drop alone; never `remove_file`                                                                                                                                    | File remains in place                                                                                                    |

Notes on the mapping:

- `TryLockError::WouldBlock` is a distinct variant, not an `OSError` subclass, so the two error
  messages cannot be confused by matching order.
- `TryLockError::Error` is documented never to contain `ErrorKind::WouldBlock`; the `WouldBlock`
  case is always the separate variant.
- `std` maps only `ErrorKind::WouldBlock` to `TryLockError::WouldBlock`. `EACCES` from `flock`
  becomes `TryLockError::Error(PermissionDenied)`. Because the file is opened read-write first, a
  `PermissionDenied` from `try_lock` itself can only be a filesystem's contention report, so
  treating it as contention matches filelock; treat it as an explicit decision with a test.
- Keep the order of `runtime_context.create` before lock acquisition so configuration errors are
  not masked by lock errors.

## Semantic traps

### Advisory `flock` versus `fcntl` record locks

Both the Python original and `std` use BSD `flock`, not POSIX `fcntl(F_SETLK)` record locks.
On Linux local filesystems the two lock families do not interact, so an external tool using
`fcntl` locks will not see this lock, and `flock` is advisory: a non-cooperating process can still
read or write the state directory. On Linux NFS (since 2.6.12) and CIFS (since 5.5), `flock` is
emulated with byte-range locks, so the families do interact there, and on CIFS the lock becomes
mandatory: I/O from another descriptor fails with `EACCES`. `fcntl` POSIX locks are per-process
and are released when any descriptor for the file closes in the process; `flock` locks belong to
the open file description. Choosing `flock` keeps exact interoperation with the Python original
and with the OS tools that use `flock`.

### Same-process reentrancy

- `flock` locks belong to the open file description on both targets. On Linux, a second
  `open(2)` of the same file creates an independent description and its `flock(LOCK_EX | LOCK_NB)`
  fails with `EWOULDBLOCK`. On macOS, XNU's `sys_flock` passes `fp->fp_glob` as the lock owner, so
  a second independent open also conflicts. Two separate `File` values in one process therefore
  contend on both targets.
- `std` documents that calling `try_lock` again on the same `File` handle, or on a
  `File::try_clone()` handle sharing the description, is unspecified and may deadlock or behave
  differently by platform. The guard must acquire once and must not be reentrant.
- Python's `FileLock` instance is reentrant through an internal `lock_counter`, but the CLI
  creates one instance per process and never reacquires; there is no reentrancy requirement to
  port.
- `File::try_clone` uses `dup`, and `fork` shares the description: closing one duplicate does not
  release the lock until all duplicates are closed. A forked child that unlocks releases the
  parent's lock on Linux. The CLI does not fork or clone the guard.

### Lock file creation and permissions

- Python creates with mode `0o666` filtered by the umask (for example 0o644 under umask 022), and
  the parent directory with `mkdir(parents=True, exist_ok=True)` (0o777 filtered by the umask).
  Rust's `OpenOptions` defaults to mode 0o666 filtered by the umask and `create_dir_all` matches
  the directory default.
- An existing lock file is opened without truncation and its mode is left unchanged. Never write
  content into the lock file; it is an empty coordination inode.
- Python refuses a symlink at the lock path with `ELOOP`. `OpenOptions::open` follows symlinks
  unless `O_NOFOLLOW` is set through `custom_flags`. Without it, a symlink at
  `lifecycle.lock` would make the lock land on the target file. Include `O_NOFOLLOW` (and
  `O_NONBLOCK`, which protects the open against a FIFO placed at the lock path).
- `std` sets `O_CLOEXEC` on files it opens, matching Python's non-inheritable descriptors.
- The file must be opened read-write: Linux NFS emulation requires a writable descriptor for an
  exclusive `flock`, and filelock opens `O_RDWR`.

### `preserve_lock_file` semantics

The lock file is a stable inode shared by all waiters. Removing it on release is a correctness
bug: a waiter blocked on the old inode can race with a newcomer that creates a new file at the
same path, splitting the lock across two inodes. `preserve_lock_file=True` keeps the pathname on
release and disables the soft fallback. In Rust: never call `remove_file` on `lifecycle.lock`, and
never replace it with a PID or marker file. The file may remain after uninstall; it contains no
state and lives under the state directory.

### Non-blocking acquisition error kinds

- Contention is `TryLockError::WouldBlock`. It maps to "lifecycle mutation is already in progress"
  (exit 2, code `lifecycle_error`).
- Every other acquisition error is `TryLockError::Error(io::Error)`: `ENOSYS`, `ENOLCK`, `ENOTSUP`,
  `EIO`, and `PermissionDenied` (unless `EACCES` is deliberately mapped to contention). It maps to
  "lifecycle mutation lock is unavailable" (exit 2, code `lifecycle_error`).
- Open and directory-creation failures (missing parent that cannot be created, `EACCES`, `ELOOP`,
  `ENOTDIR`, `EROFS`, `EMFILE`) also map to "lifecycle mutation lock is unavailable".
- Do not use `File::lock()` or any retry loop around `try_lock`: the original waits zero seconds
  and makes exactly one attempt. A retry loop would turn a fast "already in progress" failure into
  a hang.
- `File::unlock()` on a file that holds no lock may error or succeed; call it only from the guard
  that acquired the lock.

### Unlocking on drop versus explicit release

`std` has no lock guard. Closing the `File` releases the `flock`, so `Drop` is sufficient for
safety, but `Drop` cannot report an unlock error. Provide an explicit `release(self) ->
io::Result<()>` that calls `unlock()` and then closes, and call it at the end of the command
body as Python's `finally: lock.release()` does. If `unlock()` fails, closing the descriptor still
releases the lock; the error is diagnostic only. A process crash or `SIGKILL` closes the descriptor
and releases the lock; there is no stale lock state to recover, unlike an existence-marker lock.

### `EINTR`

`std`'s Unix implementation calls `flock` through `cvt`, not `cvt_r`, so it does not retry on
`EINTR`; `try_lock` can return `TryLockError::Error(e)` with `e.kind() == ErrorKind::Interrupted`.
Python's PEP 475 retries interrupted syscalls automatically when no signal handler raises. The
Rust wrapper should therefore loop on `ErrorKind::Interrupted` around `try_lock()` so an
interrupted non-blocking call is not misreported as "lock unavailable". The loop is unbounded in
the same way PEP 475 is, and `LOCK_NB` means it does not wait on the lock itself.

### NFS and network filesystems

The default state directory is local. If `OPENAI_RESPONSES_PROXY_STATE_HOME` points at a network
filesystem, behavior is the filesystem's:

- Linux NFS since 2.6.12 emulates `flock` as whole-file `fcntl` byte-range locks across clients,
  provided the file is opened for writing. Older NFS servers, or mounts using `local_lock`, scope
  locks to one client.
- CIFS/SMB on Linux since 5.5 emulates `flock` with byte-range locks and mandatory semantics.
- Filesystems without `flock` return `ENOSYS` or `ENOTSUP`; the original fails closed because
  `fallback_to_soft=False`. Rust must do the same: report "lock unavailable", never fall back to
  an existence check.

### Lock path parent creation

The Python original does not create the state directory itself; filelock's
`ensure_directory_exists` does it on the first acquisition. Rust must call `create_dir_all` on the
parent before opening the file, or the first `lifecycle.lock` open fails with `ENOENT` and the
command reports "lock unavailable" on a clean installation. `create_dir_all` errors map to the
same message.

## What still needs a recorded case or test to prove

1. **Two-process contention.** Process A holds the lock while process B runs a mutating command:
   B exits 2 with code `lifecycle_error` and "lifecycle mutation is already in progress", and
   performs no mutation. After A exits (release, normal exit, and `SIGKILL`), B acquires and
   succeeds. Use real child processes, not two descriptors in one test process.
2. **Unlocked commands.** `status` and `doctor` succeed while another process holds the lock.
3. **Same-process second open.** A second independently opened `File` on the same path returns
   `WouldBlock` on both `linux-x86_64` and `macos-arm64` CI targets.
4. **Lock file identity and permissions.** After success and after failure, `lifecycle.lock`
   exists, its content (if pre-seeded) is unchanged (no truncation), and its mode is `0o666 &
~umask` (0o644 under umask 022). It is not removed on release.
5. **Symlink at lock path.** A symlink at `lifecycle.lock` fails closed with "lock unavailable"
   and the target file is untouched (`O_NOFOLLOW`).
6. **Parent directory creation and failure.** A missing state directory is created on first
   acquisition; a state path whose parent is a regular file, or a read-only directory, reports
   "lock unavailable" with exit 2.
7. **Interrupted `try_lock`.** The retry on `ErrorKind::Interrupted` is unit-tested through an
   injectable acquisition function; forcing a real `EINTR` in `flock(LOCK_NB)` is not reliable in
   CI.
8. **Error mapping for `flock` failures.** `ENOSYS`/`ENOTSUP`/`ENOLCK` map to "lock unavailable"
   with no marker file created. A flock-less mount may not be available in CI; if not, record the
   mapping through a test double and mark the real-filesystem case unproved.
9. **`EACCES` contention parity.** Decide whether `PermissionDenied` from `try_lock` is treated
   as contention, and record a case if a filesystem can produce it; otherwise keep the behavior
   documented as a decision.
10. **Python/Rust interop.** While the Python original and the Rust binary both exist, one holds
    `lifecycle.lock` and the other reports "already in progress", proving both use compatible
    `flock` locks on the same inode.
11. **Toolchain confirmation.** The lock compiles and the same-process and two-process tests pass
    on the actual Rust 1.100.0 toolchain on both release targets (the `std` source was verified;
    the build was not run for this document).
12. **NFS/CIFS behavior.** Not tested; the documented assumption is that the default local state
    directory is used. A test over a network mount is out of scope unless an override path is
    supported there.

## Sources

Accessed 2026-12-20.

- Python original: `reference/openai-responses-proxy/src/openai_responses_proxy/cli/application.py`,
  `lifecycle/context.py`, `runtime/config.py`, `errors.py`, `cli/outcome.py`, `product_identity.py`;
  dependency pin `filelock==4.7.0` in `pyproject.toml`.
- filelock 4.7.0 on PyPI (released 2026-12-18): <https://pypi.org/project/filelock/4.7.0/>
- filelock API reference (stable): <https://py-filelock.readthedocs.io/en/stable/api.html>
- filelock changelog: <https://github.com/tox-dev/filelock/blob/main/docs/changelog.rst>
- filelock source (`main`): `src/filelock/_native/_unix.py`, `src/filelock/_core/_acquire.py`,
  `src/filelock/_core/_lock.py`, `src/filelock/_core/_state.py`, `src/filelock/_filesystem/_files.py`
- Rust 1.89.0 release announcement (file lock stabilization):
  <https://blog.rust-lang.org/2025/08/07/Rust-1.89.0/>
- `std::fs::File` (`lock`, `try_lock`, `unlock`): <https://doc.rust-lang.org/std/fs/struct.File.html>
- `std::fs::TryLockError`: <https://doc.rust-lang.org/std/fs/enum.TryLockError.html>
- `std` Unix file-lock source (`sys/fs/unix.rs`, 1.100.0 and stable) and `cvt` (`cvt` does not retry
  `EINTR`): <https://doc.rust-lang.org/1.100.0/src/std/sys/fs/unix.rs.html>
- `std` `OpenOptionsExt::mode` default `0o666`: <https://doc.rust-lang.org/std/os/unix/fs/trait.OpenOptionsExt.html>
- `flock(2)` Linux man page: <https://man7.org/linux/man-pages/man2/flock.2.html>
- `flock(2)` macOS man page: <https://keith.github.io/xcode-man-pages/flock.2.html>
- XNU `sys_flock` (`fp->fp_glob` owner):
  <https://github.com/apple-oss-distributions/xnu/blob/main/bsd/kern/kern_descrip.c>
- crates.io / docs.rs: `fs2` 0.4.3, `fs4` 1.1.1, `fd-lock` 4.0.4, `rustix` 1.1.6, `libc` 0.2.192;
  GitHub API metadata for `danburkert/fs2-rs`, `al8n/fs4`, `yoshuawuyts/fd-lock`
