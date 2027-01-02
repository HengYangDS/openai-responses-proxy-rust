//! Public help frames in the fixed boxed layout.

use openai_responses_proxy_rust_runtime::identity;

const ROOT: &str = r#"Usage: __COMMAND__ COMMAND

Single public command grammar for OpenAI Responses Proxy Rust.

╭─ Commands ───────────────────────────────────────────────────────────────────╮
│ doctor       Diagnose the installed product without mutation.                │
│ install      Install or upgrade the native user service.                     │
│ recover      Resolve an interrupted installation or purge transaction.       │
│ reload       Restart the supervised runtime, or start it when stopped.       │
│ rollback     Converge on one explicit installed or retained release.         │
│ status       Show installed state and listener health.                       │
│ uninstall    Remove the native service and optionally its owned state.       │
│ --help (-h)  Display this message and exit.                                  │
│ --version    Display application version.                                    │
╰──────────────────────────────────────────────────────────────────────────────╯"#;

const INSTALL: &str = r#"Usage: __COMMAND__ install --asset PATH --trust-anchor PATH [OPTIONS]

Install or upgrade the native user service.

╭─ Parameters ─────────────────────────────────────────────────────────────────╮
│ *  --asset PATH             Native release archive; sibling manifest,        │
│                             checksums, and signature required. [required]    │
│ *  --trust-anchor PATH      Trusted SSH allowed-signers file. [required]     │
│    --json                   Emit stable JSON for automation.                 │
│    --port INT               Loopback listener port. [default: 8792]          │
│    --timeout-seconds FLOAT  Native lifecycle deadline in seconds, at most    │
│                             3600. [default: 30.0]                            │
╰──────────────────────────────────────────────────────────────────────────────╯"#;
const STATUS: &str = r#"Usage: __COMMAND__ status [OPTIONS]

Show installed state and listener health.

╭─ Parameters ─────────────────────────────────────────────────────────────────╮
│ --json      Emit stable JSON for automation.                                 │
│ --port INT  Loopback listener port. [default: 8792]                          │
╰──────────────────────────────────────────────────────────────────────────────╯"#;
const DOCTOR: &str = r#"Usage: __COMMAND__ doctor [OPTIONS]

Diagnose the installed product without mutation.

╭─ Parameters ─────────────────────────────────────────────────────────────────╮
│ --json      Emit stable JSON for automation.                                 │
│ --port INT  Loopback listener port. [default: 8792]                          │
╰──────────────────────────────────────────────────────────────────────────────╯"#;
const RECOVER: &str = r#"Usage: __COMMAND__ recover [OPTIONS]

Resolve an interrupted installation or purge transaction.

╭─ Parameters ─────────────────────────────────────────────────────────────────╮
│ --json      Emit stable JSON for automation.                                 │
│ --port INT  Loopback listener port. [default: 8792]                          │
╰──────────────────────────────────────────────────────────────────────────────╯"#;
const RELOAD: &str = r#"Usage: __COMMAND__ reload [OPTIONS]

Restart the supervised runtime, or start it when stopped.

╭─ Parameters ─────────────────────────────────────────────────────────────────╮
│ --json                   Emit stable JSON for automation.                    │
│ --port INT               Loopback listener port. [default: 8792]             │
│ --timeout-seconds FLOAT  Native lifecycle deadline in seconds, at most 3600. │
│                          [default: 30.0]                                     │
╰──────────────────────────────────────────────────────────────────────────────╯"#;
const ROLLBACK: &str = r#"Usage: __COMMAND__ rollback --to-release STR [OPTIONS]

Converge on one explicit installed or retained release.

╭─ Parameters ─────────────────────────────────────────────────────────────────╮
│ *  --to-release STR         Exact installed or retained release to select.   │
│                             [required]                                       │
│    --json                   Emit stable JSON for automation.                 │
│    --port INT               Loopback listener port. [default: 8792]          │
│    --timeout-seconds FLOAT  Native lifecycle deadline in seconds, at most    │
│                             3600. [default: 30.0]                            │
╰──────────────────────────────────────────────────────────────────────────────╯"#;
const UNINSTALL: &str = r#"Usage: __COMMAND__ uninstall [OPTIONS]

Remove the native service and optionally its owned state.

╭─ Parameters ─────────────────────────────────────────────────────────────────╮
│ --json      Emit stable JSON for automation.                                 │
│ --port INT  Loopback listener port. [default: 8792]                          │
│ --purge     Also remove the verified installed payload.                      │
╰──────────────────────────────────────────────────────────────────────────────╯"#;

fn render(template: &str) -> String {
    template.replace("__COMMAND__", identity::COMMAND_NAME)
}

/// Render the top-level help page.
#[must_use]
pub fn root() -> String {
    render(ROOT)
}

/// Render the help page for a command name, or `None` when the name is unknown.
#[must_use]
pub fn command(name: &str) -> Option<String> {
    let template = match name {
        "install" => INSTALL,
        "status" => STATUS,
        "doctor" => DOCTOR,
        "recover" => RECOVER,
        "reload" => RELOAD,
        "rollback" => ROLLBACK,
        "uninstall" => UNINSTALL,
        _ => return None,
    };
    Some(render(template))
}
