//! Entry point of the `openai-responses-proxy` executable.

use std::process::ExitCode;

use openai_responses_proxy_cli::PUBLIC_COMMANDS;
use openai_responses_proxy_runtime::identity;

fn main() -> ExitCode {
    let mut arguments = std::env::args().skip(1);
    match arguments.next().as_deref() {
        Some("--version" | "-V") if arguments.next().is_none() => {
            println!("{} {}", identity::COMMAND_NAME, identity::VERSION);
            ExitCode::SUCCESS
        }
        Some("--help" | "-h") if arguments.next().is_none() => {
            print_help();
            ExitCode::SUCCESS
        }
        _ => {
            eprintln!("usage: {} [--help] [--version]", identity::COMMAND_NAME);
            ExitCode::from(2)
        }
    }
}

fn print_help() {
    println!("{}", identity::DISPLAY_NAME);
    println!();
    println!("usage: {} [--help] [--version]", identity::COMMAND_NAME);
    println!();
    println!("Commands:");
    for command in PUBLIC_COMMANDS {
        println!("  {command}");
    }
}
