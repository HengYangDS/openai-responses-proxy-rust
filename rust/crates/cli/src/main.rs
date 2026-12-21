//! Entry point of the `openai-responses-proxy` executable.

use std::process::ExitCode;

mod presentation;

fn main() -> ExitCode {
    let mut arguments = std::env::args().skip(1);
    match arguments.next().as_deref() {
        Some("--version" | "-V") if arguments.next().is_none() => {
            presentation::version();
            ExitCode::SUCCESS
        }
        Some("--help" | "-h") if arguments.next().is_none() => {
            presentation::help();
            ExitCode::SUCCESS
        }
        _ => {
            presentation::usage_refusal();
            ExitCode::from(2)
        }
    }
}
