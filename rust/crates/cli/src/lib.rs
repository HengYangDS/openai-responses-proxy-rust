//! Public command-line composition boundary for OpenAI Responses Proxy Rust.

pub mod cli;

pub use cli::PUBLIC_COMMANDS;
pub use openai_responses_proxy_rust_lifecycle as lifecycle;
pub use openai_responses_proxy_rust_runtime as runtime;
pub use openai_responses_proxy_rust_serving as serving;
