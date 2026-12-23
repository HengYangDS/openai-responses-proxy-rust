//! Entry point of the `openai-responses-proxy-rust` executable.

use std::process::ExitCode;

mod presentation;

fn main() -> ExitCode {
    presentation::install_diagnostics();
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let (code, stdout, stderr) = openai_responses_proxy_rust_cli::cli::application::run(&arguments);
    if let Some(text) = stdout {
        presentation::stdout(&text);
    }
    if let Some(text) = stderr {
        presentation::stderr(&text);
    }
    ExitCode::from(code as u8)
}
