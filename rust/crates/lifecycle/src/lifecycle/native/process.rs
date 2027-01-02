//! Process inspection and bounded termination for native runtime generations.

use openai_responses_proxy_rust_runtime::errors;
use std::path::Path;
use std::time::{Duration, Instant};

use super::super::system_tools;

/// One process row from `ps`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProcessRow {
    /// Process id.
    pub pid: i64,
    /// Owner user id text.
    pub uid: String,
    /// Command text.
    pub command: String,
}

fn ps_tool() -> errors::Result<std::path::PathBuf> {
    system_tools::posix_tool("ps")
        .ok_or_else(|| errors::plain("native process inspection tool is unavailable: ps"))
}

fn kill_tool() -> errors::Result<std::path::PathBuf> {
    system_tools::posix_tool("kill")
        .ok_or_else(|| errors::plain("native process signal tool is unavailable: kill"))
}

/// The numeric user id of the current process.
pub fn current_uid() -> errors::Result<String> {
    let id = system_tools::posix_tool("id")
        .ok_or_else(|| errors::plain("native user identity tool is unavailable: id"))?;
    let output = system_tools::run_text(&id, &["-u"], "native user identity lookup")?;
    system_tools::require_success(&output, "native user identity lookup")?;
    let text = output.stdout_text().trim().to_string();
    if text.is_empty() || !text.chars().all(|character| character.is_ascii_digit()) {
        return Err(errors::plain("native user identity is unavailable"));
    }
    Ok(text)
}

/// All processes visible to `ps`, parsed into rows.
pub fn processes() -> errors::Result<Vec<ProcessRow>> {
    let ps = ps_tool()?;
    let output = system_tools::run_text(
        &ps,
        &["-axww", "-o", "pid=,uid=,args="],
        "native process inspection",
    )?;
    if output.code != 0 {
        return Err(errors::plain("native process inspection failed"));
    }
    let mut rows = Vec::new();
    for line in output.stdout_text().lines() {
        let mut rest = line.trim_start();
        if rest.is_empty() {
            continue;
        }
        let Some(pid_end) = rest.find(char::is_whitespace) else {
            continue;
        };
        let Ok(pid) = rest[..pid_end].parse::<i64>() else {
            continue;
        };
        rest = rest[pid_end..].trim_start();
        let Some(uid_end) = rest.find(char::is_whitespace) else {
            continue;
        };
        let uid = rest[..uid_end].to_string();
        rest = rest[uid_end..].trim_start();
        if rest.is_empty() {
            continue;
        }
        rows.push(ProcessRow {
            pid,
            uid,
            command: rest.to_string(),
        });
    }
    Ok(rows)
}

fn row_matches(row: &ProcessRow, uid: &str, executable: &str, roles: &[&str]) -> bool {
    let executable_prefix = row.command == executable
        || row
            .command
            .strip_prefix(executable)
            .is_some_and(|rest| rest.starts_with(char::is_whitespace));
    row.uid == uid
        && executable_prefix
        && (roles.is_empty()
            || row
                .command
                .split_whitespace()
                .any(|token| roles.contains(&token)))
}

/// Return the current user's process ids whose arguments name this executable and one role.
pub fn pids_for(executable: &str, roles: &[&str]) -> errors::Result<Vec<i64>> {
    let uid = current_uid()?;
    let mut pids: Vec<i64> = processes()?
        .into_iter()
        .filter(|row| row_matches(row, &uid, executable, roles))
        .map(|row| row.pid)
        .collect();
    pids.sort_unstable();
    Ok(pids)
}

/// Return the observed command line for one process, for bounded diagnostics.
#[must_use]
pub fn describe(pid: i64) -> String {
    processes()
        .ok()
        .and_then(|rows| rows.into_iter().find(|row| row.pid == pid))
        .map(|row| row.command)
        .unwrap_or_else(|| "<absent>".to_string())
}

/// Prove one process id is the current user's process for this executable and role.
pub fn pid_matches(pid: i64, executable: &str, roles: &[&str]) -> errors::Result<bool> {
    let uid = current_uid()?;
    Ok(processes()?
        .into_iter()
        .any(|row| row.pid == pid && row_matches(&row, &uid, executable, roles)))
}

fn signal(argument: &str, pids: &[i64], executable: &str, roles: &[&str]) -> errors::Result<()> {
    let kill = kill_tool()?;
    for pid in pids {
        if !pid_matches(*pid, executable, roles)? {
            continue;
        }
        let output = system_tools::run_bounded(
            &kill,
            &[argument, &pid.to_string()],
            None,
            Duration::from_secs(5),
            "native process termination",
        )?;
        if output.code != 0 && pid_matches(*pid, executable, roles)? {
            return Err(errors::plain("native process termination failed"));
        }
    }
    Ok(())
}

/// Terminate the given verified processes, escalating to SIGKILL after `timeout` and waiting up to five more seconds for them to exit.
pub fn terminate(
    pids: &[i64],
    executable: &str,
    roles: &[&str],
    timeout: Duration,
) -> errors::Result<usize> {
    let owned = |pid: i64| pid_matches(pid, executable, roles).unwrap_or(false);
    let pids: Vec<i64> = pids.iter().copied().filter(|pid| owned(*pid)).collect();
    if pids.is_empty() {
        return Ok(0);
    }
    signal("-TERM", &pids, executable, roles)?;
    let deadline = Instant::now() + timeout;
    while Instant::now() < deadline {
        if !pids.iter().any(|pid| owned(*pid)) {
            return Ok(pids.len());
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    let remaining: Vec<i64> = pids.iter().copied().filter(|pid| owned(*pid)).collect();
    if !remaining.is_empty() {
        signal("-KILL", &remaining, executable, roles)?;
        let kill_deadline = Instant::now() + Duration::from_secs(5);
        while Instant::now() < kill_deadline && remaining.iter().any(|pid| owned(*pid)) {
            std::thread::sleep(Duration::from_millis(100));
        }
        if remaining.iter().any(|pid| owned(*pid)) {
            return Err(errors::plain("native runtime process did not exit"));
        }
    }
    Ok(pids.len())
}

/// Terminate every listener or watchdog process owned by one generation.
pub fn terminate_runtime(
    executable: &Path,
    roles: &[&str],
    timeout: Duration,
) -> errors::Result<usize> {
    let executable = executable.to_string_lossy().into_owned();
    let pids = pids_for(&executable, roles)?;
    terminate(&pids, &executable, roles, timeout)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn process_rows_never_trust_another_users_command() {
        let row = ProcessRow {
            pid: 10,
            uid: "501".into(),
            command: "/opt/product/bin/openai-responses-proxy-rust --internal-listener".into(),
        };
        assert!(row_matches(
            &row,
            "501",
            "/opt/product/bin/openai-responses-proxy-rust",
            &["--internal-listener"]
        ));
        assert!(!row_matches(
            &row,
            "502",
            "/opt/product/bin/openai-responses-proxy-rust",
            &["--internal-listener"]
        ));
    }

    #[test]
    fn pid_proof_rejects_a_pid_with_a_foreign_executable() {
        let pid = std::process::id() as i64;
        assert!(
            !pid_matches(
                pid,
                "/nonexistent/openai-responses-proxy-rust",
                &["--internal-listener"]
            )
            .unwrap()
        );
    }

    #[test]
    fn current_uid_is_numeric() {
        let uid = current_uid().unwrap();
        assert!(uid.chars().all(|character| character.is_ascii_digit()));
    }
}
