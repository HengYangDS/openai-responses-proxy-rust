//! Trusted system tools and bounded command execution for native lifecycle operations.

use openai_responses_proxy_rust_runtime::errors;
use std::io::{Read, Write};
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

/// System directories searched for trusted tools.
pub const TRUSTED_DIRECTORIES: [&str; 5] = [
    "/usr/bin",
    "/bin",
    "/usr/sbin",
    "/sbin",
    "/run/current-system/sw/bin",
];

/// Output of one bounded tool invocation.
#[derive(Debug)]
pub struct ToolOutput {
    /// Exit code.
    pub code: i32,
    /// Standard output bytes.
    pub stdout: Vec<u8>,
    /// Standard error bytes.
    pub stderr: Vec<u8>,
}

impl ToolOutput {
    /// Standard output decoded as lossy UTF-8.
    #[must_use]
    pub fn stdout_text(&self) -> String {
        String::from_utf8_lossy(&self.stdout).into_owned()
    }

    /// Standard error decoded as lossy UTF-8.
    #[must_use]
    pub fn stderr_text(&self) -> String {
        String::from_utf8_lossy(&self.stderr).into_owned()
    }
}

fn trusted(path: &Path) -> bool {
    let Ok(metadata) = std::fs::metadata(path) else {
        return false;
    };
    metadata.is_file() && metadata.uid() == 0 && metadata.mode() & 0o022 == 0
}

/// Resolve one tool from trusted system directories, never from the caller's `PATH`.
#[must_use]
pub fn posix_tool(name: &str) -> Option<PathBuf> {
    for directory in TRUSTED_DIRECTORIES {
        let candidate = Path::new(directory).join(name);
        if let Ok(resolved) = candidate.canonicalize()
            && trusted(&resolved)
        {
            return Some(resolved);
        }
    }
    None
}

fn reader<R: Read + Send + 'static>(mut stream: R) -> JoinHandle<Vec<u8>> {
    std::thread::spawn(move || {
        let mut out = Vec::new();
        let _ = stream.read_to_end(&mut out);
        out
    })
}

fn writer(mut stream: std::process::ChildStdin, content: Vec<u8>) -> JoinHandle<()> {
    std::thread::spawn(move || {
        let _ = stream.write_all(&content);
    })
}

fn join(handle: JoinHandle<Vec<u8>>) -> Vec<u8> {
    handle.join().unwrap_or_default()
}

/// Run one bounded command with optional standard input.
pub fn run_bounded(
    program: &Path,
    args: &[&str],
    stdin: Option<&[u8]>,
    timeout: Duration,
    step: &str,
) -> errors::Result<ToolOutput> {
    run_bounded_with_env(program, args, stdin, &[], timeout, step)
}

/// Run one bounded command with an exact environment instead of the inherited one.
pub fn run_bounded_with_env(
    program: &Path,
    args: &[&str],
    stdin: Option<&[u8]>,
    environment: &[(String, String)],
    timeout: Duration,
    step: &str,
) -> errors::Result<ToolOutput> {
    let mut command = Command::new(program);
    command
        .args(args)
        .stdin(if stdin.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    if !environment.is_empty() {
        command
            .env_clear()
            .envs(environment.iter().map(|(k, v)| (k, v)));
    }
    let mut child = command
        .spawn()
        .map_err(|_| format!("{step} could not start"))?;
    let stdin_writer = stdin
        .and_then(|_| child.stdin.take())
        .map(|pipe| writer(pipe, stdin.unwrap_or_default().to_vec()));
    let stdout = child.stdout.take().map(reader);
    let stderr = child.stderr.take().map(reader);
    let deadline = Instant::now() + timeout;
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) => {
                if Instant::now() >= deadline {
                    let _ = child.kill();
                    let _ = child.wait();
                    if let Some(handle) = stdin_writer {
                        let _ = handle.join();
                    }
                    return Err(errors::plain(format!("{step} timed out")));
                }
                std::thread::sleep(Duration::from_millis(20));
            }
            Err(_) => return Err(errors::plain(format!("{step} could not be observed"))),
        }
    };
    if let Some(handle) = stdin_writer {
        let _ = handle.join();
    }
    Ok(ToolOutput {
        code: status.code().unwrap_or(-1),
        stdout: stdout.map(join).unwrap_or_default(),
        stderr: stderr.map(join).unwrap_or_default(),
    })
}

/// Run one bounded command (30-second limit) and return its raw output bytes.
pub fn run_text(program: &Path, args: &[&str], step: &str) -> errors::Result<ToolOutput> {
    let output = run_bounded(program, args, None, Duration::from_secs(30), step)?;
    Ok(output)
}

/// Require the exact command's successful exit.
pub fn require_success(output: &ToolOutput, step: &str) -> errors::Result<()> {
    if output.code == 0 {
        return Ok(());
    }
    let detail = output.stderr_text();
    let detail = detail.trim();
    if detail.is_empty() {
        Err(errors::plain(format!(
            "{step} failed (exit {})",
            output.code
        )))
    } else {
        Err(errors::plain(format!(
            "{step} failed (exit {}): {detail}",
            output.code
        )))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trusted_tools_resolve_only_from_system_directories() {
        let sh = posix_tool("sh").expect("sh");
        assert!(
            TRUSTED_DIRECTORIES
                .iter()
                .any(|directory| sh.starts_with(directory))
        );
        assert!(posix_tool("definitely-not-a-product-tool").is_none());
    }

    #[test]
    fn run_bounded_captures_output_and_times_out() {
        let sh = posix_tool("sh").unwrap();
        let output = run_bounded(
            &sh,
            &["-c", "printf hello"],
            None,
            Duration::from_secs(5),
            "test command",
        )
        .unwrap();
        assert_eq!(output.code, 0);
        assert_eq!(output.stdout_text(), "hello");
        let error = run_bounded(
            &sh,
            &["-c", "sleep 5"],
            None,
            Duration::from_millis(100),
            "test timeout",
        )
        .unwrap_err();
        assert_eq!(error, "test timeout timed out");
    }
}
