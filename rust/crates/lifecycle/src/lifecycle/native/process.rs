//! Process inspection and bounded termination for native runtime generations.

use std::path::Path;
use std::time::{Duration, Instant};

use super::super::system_tools;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProcessRow {
    pub pid: i64,
    pub uid: String,
    pub command: String,
}

fn ps_tool() -> Result<std::path::PathBuf, String> {
    system_tools::posix_tool("ps")
        .ok_or_else(|| "native process inspection tool is unavailable: ps".to_string())
}

fn kill_tool() -> Result<std::path::PathBuf, String> {
    system_tools::posix_tool("kill")
        .ok_or_else(|| "native process signal tool is unavailable: kill".to_string())
}

pub fn current_uid() -> Result<String, String> {
    let id = system_tools::posix_tool("id")
        .ok_or_else(|| "native user identity tool is unavailable: id".to_string())?;
    let output = system_tools::run_text(&id, &["-u"], "native user identity lookup")?;
    system_tools::require_success(&output, "native user identity lookup")?;
    let text = output.stdout_text().trim().to_string();
    if text.is_empty() || !text.chars().all(|character| character.is_ascii_digit()) {
        return Err("native user identity is unavailable".to_string());
    }
    Ok(text)
}

pub fn processes() -> Result<Vec<ProcessRow>, String> {
    let ps = ps_tool()?;
    let output = system_tools::run_text(
        &ps,
        &["-axww", "-o", "pid=,uid=,args="],
        "native process inspection",
    )?;
    if output.code != 0 {
        return Err("native process inspection failed".to_string());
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
    row.uid == uid
        && row.command.contains(executable)
        && (roles.is_empty()
            || row
                .command
                .split_whitespace()
                .any(|token| roles.contains(&token)))
}

/// Return the current user's process ids whose arguments name this executable and one role.
pub fn pids_for(executable: &str, roles: &[&str]) -> Result<Vec<i64>, String> {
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
pub fn describe(pid: i64) -> String {
    processes()
        .ok()
        .and_then(|rows| rows.into_iter().find(|row| row.pid == pid))
        .map(|row| row.command)
        .unwrap_or_else(|| "<absent>".to_string())
}

/// Prove one process id is the current user's process for this executable and role.
pub fn pid_matches(pid: i64, executable: &str, roles: &[&str]) -> Result<bool, String> {
    let uid = current_uid()?;
    Ok(processes()?
        .into_iter()
        .any(|row| row.pid == pid && row_matches(&row, &uid, executable, roles)))
}

fn alive(pid: i64) -> bool {
    processes()
        .map(|rows| rows.into_iter().any(|row| row.pid == pid))
        .unwrap_or(false)
}

fn signal(argument: &str, pids: &[i64]) -> Result<(), String> {
    if pids.is_empty() {
        return Ok(());
    }
    let kill = kill_tool()?;
    let mut args = vec![argument.to_string()];
    args.extend(pids.iter().map(|pid| pid.to_string()));
    let borrowed: Vec<&str> = args.iter().map(String::as_str).collect();
    let output = system_tools::run_bounded(
        &kill,
        &borrowed,
        None,
        Duration::from_secs(5),
        "native process termination",
    )?;
    if output.code != 0 {
        return Err("native process termination failed".to_string());
    }
    Ok(())
}

/// Terminate the given processes and prove they exit within the deadline.
pub fn terminate(pids: &[i64], timeout: Duration) -> Result<usize, String> {
    if pids.is_empty() {
        return Ok(0);
    }
    signal("-TERM", pids)?;
    let deadline = Instant::now() + timeout;
    while Instant::now() < deadline {
        if !pids.iter().any(|pid| alive(*pid)) {
            return Ok(pids.len());
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    let remaining: Vec<i64> = pids.iter().copied().filter(|pid| alive(*pid)).collect();
    if !remaining.is_empty() {
        signal("-KILL", &remaining)?;
        let kill_deadline = Instant::now() + Duration::from_secs(5);
        while Instant::now() < kill_deadline && remaining.iter().any(|pid| alive(*pid)) {
            std::thread::sleep(Duration::from_millis(100));
        }
        if remaining.iter().any(|pid| alive(*pid)) {
            return Err("native runtime process did not exit".to_string());
        }
    }
    Ok(pids.len())
}

/// Terminate every listener, handoff child or watchdog process owned by one generation.
pub fn terminate_runtime(
    executable: &Path,
    roles: &[&str],
    timeout: Duration,
) -> Result<usize, String> {
    let executable = executable.to_string_lossy().into_owned();
    let pids = pids_for(&executable, roles)?;
    terminate(&pids, timeout)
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
    fn current_uid_is_numeric() {
        let uid = current_uid().unwrap();
        assert!(uid.chars().all(|character| character.is_ascii_digit()));
    }
}
