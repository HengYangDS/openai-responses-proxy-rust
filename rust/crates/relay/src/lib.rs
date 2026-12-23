//! Relay between OpenAI Responses clients and third-party providers.

pub mod relay;

pub use openai_responses_proxy_rust_protocol as protocol;
pub use openai_responses_proxy_rust_runtime as runtime;
