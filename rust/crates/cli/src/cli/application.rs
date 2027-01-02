//! Public command grammar and process entry.

use serde_json::{Value, json};

use openai_responses_proxy_rust_lifecycle::lifecycle::{runtime_spec, watchdog};
use openai_responses_proxy_rust_runtime::{config, errors, identity};
use openai_responses_proxy_rust_serving::serving::{entrypoint, roles};

use super::commands::{self, CommandError};
use super::help;
use super::json;
use super::outcome::{self, Failure, command_line};
use super::presentation;

/// The public CLI command names in help order.
pub const PUBLIC_COMMANDS: [&str; 7] = [
    "install",
    "status",
    "doctor",
    "recover",
    "reload",
    "rollback",
    "uninstall",
];
/// The longest accepted wait deadline in seconds.
pub const MAXIMUM_DEADLINE_SECONDS: f64 = 3600.0;

/// Command-line options shared by every public command.
#[derive(Clone, Debug)]
pub struct Options {
    /// Whether output is emitted as JSON.
    pub json: bool,
    /// The loopback listener port.
    pub port: i64,
    /// Whether the port was passed explicitly on the command line.
    pub port_explicit: bool,
    /// The wait deadline in seconds.
    pub timeout_seconds: f64,
    /// Whether uninstall also removes owned data.
    pub purge: bool,
    /// The release asset archive path passed to install.
    pub asset: Option<String>,
    /// The release signing trust anchor path passed to install.
    pub trust_anchor: Option<String>,
    /// The target release version passed to rollback.
    pub to_release: Option<String>,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            json: false,
            port: config::DEFAULT_PORT,
            port_explicit: false,
            timeout_seconds: 30.0,
            purge: false,
            asset: None,
            trust_anchor: None,
            to_release: None,
        }
    }
}

fn parse_port(raw: &str) -> errors::Result<i64> {
    if raw.is_empty() || !raw.chars().all(|character| character.is_ascii_digit()) {
        return Err(errors::plain(
            "Invalid value for --port: a port is a whole number written in decimal digits",
        ));
    }
    let digits = raw.trim_start_matches('0');
    let digits = if digits.is_empty() { "0" } else { digits };
    if digits.len() > 5 {
        return Err(errors::plain(
            "Invalid value for --port: a port is at most 65535",
        ));
    }
    let value: i64 = digits
        .parse()
        .map_err(|_| errors::plain("Invalid value for --port: a port is at most 65535"))?;
    if value < 1 {
        return Err(errors::plain(format!(
            "Invalid value \"{raw}\" for --port. Must be >= 1."
        )));
    }
    if value > 65535 {
        return Err(errors::plain(format!(
            "Invalid value \"{raw}\" for --port. Must be <= 65535."
        )));
    }
    Ok(value)
}

fn parse_timeout(raw: &str) -> errors::Result<f64> {
    let value: f64 = raw.parse().map_err(|_| {
        errors::plain(format!(
            "Invalid value for --timeout-seconds: {raw} is not a number"
        ))
    })?;
    if value.is_nan() || value <= 0.0 {
        return Err(errors::plain(format!(
            "Invalid value \"{raw}\" for --timeout-seconds. Must be > 0."
        )));
    }
    if value > MAXIMUM_DEADLINE_SECONDS {
        return Err(errors::plain(format!(
            "Invalid value \"{raw}\" for --timeout-seconds. Must be <= 3600."
        )));
    }
    Ok(value)
}

fn allows(command: &str, flag: &str) -> bool {
    match flag {
        "--json" | "--port" => true,
        "--timeout-seconds" => matches!(command, "install" | "reload" | "rollback"),
        "--purge" => command == "uninstall",
        "--asset" | "--trust-anchor" => command == "install",
        "--to-release" => command == "rollback",
        _ => false,
    }
}

fn parse_options(command: &str, args: &[String]) -> errors::Result<Options> {
    let mut options = Options::default();
    let mut seen = std::collections::BTreeSet::new();
    let mut index = 0;
    while index < args.len() {
        let arg = &args[index];
        let (name, inline) = match arg.split_once('=') {
            Some((name, value)) if arg.starts_with("--") => (name, Some(value)),
            _ => (arg.as_str(), None),
        };
        if !arg.starts_with('-') {
            return Err(errors::plain(format!("Unexpected argument: {arg}.")));
        }
        if !allows(command, name) {
            return Err(errors::plain(format!("Unknown option: {arg}.")));
        }
        if !seen.insert(name.to_string()) {
            return Err(errors::plain(format!(
                "Option {name} was given more than once."
            )));
        }
        let take_value = |index: &mut usize, name: &str| -> errors::Result<String> {
            if let Some(value) = inline {
                return Ok(value.to_string());
            }
            *index += 1;
            args.get(*index).cloned().ok_or_else(|| {
                errors::plain(format!(
                    "Command \"{command}\" option {name} requires an argument."
                ))
            })
        };
        match name {
            "--json" => {
                if inline.is_some() {
                    return Err(errors::plain(format!("Unknown option: {arg}.")));
                }
                options.json = true;
            }
            "--purge" => {
                if inline.is_some() {
                    return Err(errors::plain(format!("Unknown option: {arg}.")));
                }
                options.purge = true;
            }
            "--port" => {
                let value = take_value(&mut index, name)?;
                options.port = parse_port(&value)?;
                options.port_explicit = true;
            }
            "--timeout-seconds" => {
                let value = take_value(&mut index, name)?;
                options.timeout_seconds = parse_timeout(&value)?;
            }
            "--asset" => options.asset = Some(take_value(&mut index, name)?),
            "--trust-anchor" => options.trust_anchor = Some(take_value(&mut index, name)?),
            "--to-release" => options.to_release = Some(take_value(&mut index, name)?),
            _ => return Err(errors::plain(format!("Unknown option: {arg}."))),
        }
        index += 1;
    }
    if command == "install" && options.asset.is_none() {
        return Err("Command \"install\" is missing required option --asset.".into());
    }
    if command == "install" && options.trust_anchor.is_none() {
        return Err("Command \"install\" is missing required option --trust-anchor.".into());
    }
    if command == "rollback" && options.to_release.is_none() {
        return Err("Command \"rollback\" is missing required option --to-release.".into());
    }
    Ok(options)
}

fn failure_text(failure: &Failure, as_json: bool) -> (Option<String>, Option<String>) {
    if as_json {
        let value = json!({
            "error": {
                "code": failure.code,
                "message": failure.problem,
                "next": failure.next_command,
            }
        });
        return (None, Some(format!("{}\n", json::dumps(&value))));
    }
    (
        None,
        Some(format!(
            "{}\n",
            presentation::error(&failure.problem, &failure.next_command)
        )),
    )
}

fn error_result(
    message: &str,
    as_json: bool,
    next_command: &str,
) -> (i32, Option<String>, Option<String>) {
    let failure = Failure::new("usage_error", message, next_command);
    let (stdout, stderr) = failure_text(&failure, as_json);
    (failure.exit_code, stdout, stderr)
}

fn render_success(
    success: &outcome::Success,
    as_json: bool,
) -> (i32, Option<String>, Option<String>) {
    if as_json {
        let mut evidence = success.evidence.clone();
        evidence.insert(
            "next".into(),
            match &success.next_command {
                Some(next) => Value::String(next.clone()),
                None => Value::Null,
            },
        );
        let text = json::dumps(&Value::Object(evidence));
        return (success.exit_code, Some(format!("{text}\n")), None);
    }
    let evidence = Value::Object(success.evidence.clone());
    let rendered = presentation::render(&success.command, Some(&evidence)).unwrap_or_default();
    if rendered.is_empty() {
        (success.exit_code, None, None)
    } else {
        (success.exit_code, Some(format!("{rendered}\n")), None)
    }
}

fn execute(
    command: &str,
    options: Options,
    as_json: bool,
) -> (i32, Option<String>, Option<String>) {
    match commands::dispatch(command, &options) {
        Ok(value) => match outcome::admit(command, Some(&value)) {
            Ok(success) => render_success(&success, as_json),
            Err(_) => {
                let failure = Failure::new(
                    "internal_error",
                    "product command failed unexpectedly",
                    command_line(&["doctor"]),
                );
                let (stdout, stderr) = failure_text(&failure, as_json);
                (failure.exit_code, stdout, stderr)
            }
        },
        Err(CommandError {
            code,
            message,
            next_command,
        }) => {
            let failure = Failure::new(&code, message, next_command);
            let (stdout, stderr) = failure_text(&failure, as_json);
            (failure.exit_code, stdout, stderr)
        }
    }
}

fn internal_failure(error: &errors::ProductError) -> (i32, Option<String>, Option<String>) {
    let message = error
        .message_of(errors::INSTALL)
        .map(str::to_string)
        .unwrap_or_else(|| error.to_string());
    let failure = Failure::new("lifecycle_error", message, command_line(&["doctor"]));
    let (stdout, stderr) = failure_text(&failure, false);
    (failure.exit_code, stdout, stderr)
}

fn run_internal(arguments: &[String]) -> (i32, Option<String>, Option<String>) {
    if arguments.len() != 1 {
        return error_result(
            "internal service mode accepts no additional arguments",
            false,
            &command_line(&["doctor"]),
        );
    }
    let mode = arguments[0].as_str();
    if mode == roles::PREWARM_MODE {
        return (0, None, None);
    }
    let executable = match roles::current_executable() {
        Ok(executable) => executable,
        Err(error) => return internal_failure(&error),
    };
    let carrier = match runtime_spec::from_executable(&Value::String(
        executable.to_string_lossy().into_owned(),
    )) {
        Ok(carrier) => carrier,
        Err(error) => return internal_failure(&error),
    };
    let environment = match runtime_spec::environment(&carrier) {
        Ok(environment) => environment,
        Err(error) => return internal_failure(&error),
    };
    let Value::Object(environment) = environment else {
        return internal_failure(&errors::plain(
            "runtime configuration environment is invalid",
        ));
    };
    let source: std::collections::HashMap<String, String> = environment
        .into_iter()
        .filter_map(|(name, value)| value.as_str().map(|text| (name, text.to_string())))
        .collect();
    let configured = entrypoint::configure(source);
    match mode {
        roles::LISTENER_MODE => (entrypoint::run(configured), None, None),
        roles::WATCHDOG_MODE => (watchdog::run(), None, None),
        _ => error_result(
            "unknown internal service mode",
            false,
            &command_line(&["doctor"]),
        ),
    }
}

/// Run the CLI with arguments and return the exit code, standard output and standard error.
#[must_use]
pub fn run(arguments: &[String]) -> (i32, Option<String>, Option<String>) {
    let as_json = arguments.iter().any(|argument| argument == "--json");
    if arguments
        .first()
        .is_some_and(|argument| argument.starts_with("--internal-"))
    {
        return run_internal(arguments);
    }
    if arguments.is_empty() {
        return (0, Some(format!("{}\n", help::root())), None);
    }
    let first = arguments[0].as_str();
    if first == "--help" || first == "-h" {
        return (0, Some(format!("{}\n", help::root())), None);
    }
    if first == "--version" || first == "-V" {
        return (0, Some(format!("{}\n", identity::VERSION)), None);
    }
    if first.starts_with('-') {
        return error_result(
            &format!("Unknown option: {first}."),
            as_json,
            &command_line(&["--help"]),
        );
    }
    if !PUBLIC_COMMANDS.contains(&first) {
        return error_result(
            &format!("Unknown command: {first}."),
            as_json,
            &command_line(&["--help"]),
        );
    }
    if arguments
        .get(1)
        .is_some_and(|argument| argument == "--help" || argument == "-h")
        && let Some(text) = help::command(first)
    {
        return (0, Some(format!("{text}\n")), None);
    }
    let options = match parse_options(first, &arguments[1..]) {
        Ok(options) => options,
        Err(message) => {
            return error_result(
                &message.to_string(),
                as_json,
                &command_line(&[first, "--help"]),
            );
        }
    };
    let as_json = options.json;
    execute(first, options, as_json)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn port_converter_rejects_non_decimal_and_bounds() {
        assert_eq!(parse_port("00001").unwrap(), 1);
        assert_eq!(parse_port("65535").unwrap(), 65535);
        assert_eq!(
            parse_port("abc").unwrap_err(),
            "Invalid value for --port: a port is a whole number written in decimal digits"
        );
        assert_eq!(
            parse_port("0").unwrap_err(),
            "Invalid value \"0\" for --port. Must be >= 1."
        );
        assert_eq!(
            parse_port("65536").unwrap_err(),
            "Invalid value \"65536\" for --port. Must be <= 65535."
        );
    }
}
