//! Installation, supervision, and transaction lifecycle for the proxy service.

pub mod lifecycle;

pub use openai_responses_proxy_rust_runtime as runtime;
pub use openai_responses_proxy_rust_serving as serving;
