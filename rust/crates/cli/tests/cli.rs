use std::process::Command;

use openai_responses_proxy_rust_cli::PUBLIC_COMMANDS;

const VERSION: &str = include_str!("../../../../VERSION");

struct TempRoot(std::path::PathBuf);

impl Drop for TempRoot {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn binary(arguments: &[&str]) -> std::process::Output {
    let root = TempRoot(std::env::temp_dir().join(format!(
        "orpr-cli-surface-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    )));
    std::fs::create_dir_all(&root.0).unwrap();
    Command::new(env!("CARGO_BIN_EXE_openai-responses-proxy-rust"))
        .args(arguments)
        .env_clear()
        .env("HOME", &root.0)
        .env("PATH", "/usr/bin:/bin")
        .env("OPENAI_RESPONSES_PROXY_RUST_HOME", root.0.join("install"))
        .env(
            "OPENAI_RESPONSES_PROXY_RUST_STATE_HOME",
            root.0.join("state"),
        )
        .output()
        .expect("binary runs")
}

#[test]
fn version_reports_product_identity_and_version_file() {
    let output = binary(&["--version"]);
    assert!(output.status.success());
    let expected = format!("{}\n", VERSION.trim());
    assert_eq!(String::from_utf8(output.stdout).unwrap(), expected);
}

#[test]
fn help_lists_every_public_command() {
    let output = binary(&["--help"]);
    assert!(output.status.success());
    let stdout = String::from_utf8(output.stdout).unwrap();
    for command in PUBLIC_COMMANDS {
        assert!(
            stdout.contains(&format!("│ {command}")),
            "help is missing {command}"
        );
    }
}

#[test]
fn unknown_arguments_fail_with_usage() {
    let output = binary(&["--unknown"]);
    assert_eq!(output.status.code(), Some(2));
    assert!(
        String::from_utf8(output.stderr)
            .unwrap()
            .contains("Unknown option: --unknown.")
    );
}

#[test]
fn unknown_command_fails_with_usage() {
    let output = binary(&["bogus"]);
    assert_eq!(output.status.code(), Some(2));
    assert!(
        String::from_utf8(output.stderr)
            .unwrap()
            .contains("Unknown command: bogus.")
    );
}

#[test]
fn help_is_only_recognised_as_the_first_option() {
    let output = binary(&["install", "--asset", "-h"]);
    assert_eq!(output.status.code(), Some(2));
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert!(
        stderr.contains("Command \"install\" is missing required option --trust-anchor."),
        "{stderr}"
    );
    assert!(!stderr.contains("Commands"), "{stderr}");
}

#[test]
fn missing_required_option_names_the_option() {
    let output = binary(&["install"]);
    assert_eq!(output.status.code(), Some(2));
    assert!(
        String::from_utf8(output.stderr)
            .unwrap()
            .contains("Command \"install\" is missing required option --asset.")
    );
}

#[test]
fn duplicate_options_are_rejected() {
    let output = binary(&["status", "--port", "8793", "--port", "8794"]);
    assert_eq!(output.status.code(), Some(2));
    assert!(
        String::from_utf8(output.stderr)
            .unwrap()
            .contains("Option --port was given more than once.")
    );
}

#[test]
fn command_help_prints_when_first_after_command() {
    let output = binary(&["status", "--help"]);
    assert!(output.status.success());
    let stdout = String::from_utf8(output.stdout).unwrap();
    assert!(
        stdout.contains("Usage:") && stdout.contains("status"),
        "{stdout}"
    );
}
