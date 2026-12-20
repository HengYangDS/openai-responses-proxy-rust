//! Public command-line composition boundary for OpenAI Responses Proxy.

pub use openai_responses_proxy_lifecycle as lifecycle;
pub use openai_responses_proxy_runtime as runtime;
pub use openai_responses_proxy_serving as serving;

/// The public commands of the product. Each command arrives with its own port unit.
pub const PUBLIC_COMMANDS: [&str; 7] = [
    "install",
    "status",
    "doctor",
    "recover",
    "reload",
    "rollback",
    "uninstall",
];
