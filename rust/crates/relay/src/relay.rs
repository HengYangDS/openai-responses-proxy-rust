//! Relay engine: upstream exchange, streaming, recovery, and operational logging.

mod addressing;
mod admission;
mod clock;
mod context;
mod cooldown;
mod downstream;
mod encoded;
mod exchange;
mod exchange_decision;
mod exchange_recovery;
mod exchange_retry;
mod exchange_state;
mod operational_log;
mod relay_stream;
mod responses;
mod responses_exchange;
mod settings;
mod sse;
mod telemetry;
#[cfg(test)]
mod tests;
pub mod transport;
mod upstream;
mod upstream_client;
mod upstream_handlers;
mod upstream_io;

pub use admission::HandlerGuard;
pub use context::{ContextScope, RelayContext, scope};
pub use downstream::DOWNSTREAM_DEADLINE;

