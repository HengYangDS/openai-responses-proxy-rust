use std::process::Command;

use openai_responses_proxy_rust_cli::PUBLIC_COMMANDS;

const VERSION: &str = include_str!("../../../../VERSION");

fn binary(arguments: &[&str]) -> std::process::Output {
    let root = std::env::temp_dir().join(format!(
        "orpr-cli-surface-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(&root).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_openai-responses-proxy-rust"))
        .args(arguments)
        .env_clear()
        .env("HOME", &root)
        .env("PATH", "/usr/bin:/bin")
        .env("OPENAI_RESPONSES_PROXY_RUST_HOME", root.join("install"))
        .env("OPENAI_RESPONSES_PROXY_RUST_STATE_HOME", root.join("state"))
        .output()
        .expect("binary runs");
    let _ = std::fs::remove_dir_all(&root);
    output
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
            .contains("unknown command: bogus")
    );
}
