//! Local HTTP serving, routes, and runtime identity for the proxy.

pub mod control;
pub mod digest;
pub mod entrypoint;
pub mod identity;
pub mod inventory;
pub mod roles;
pub mod server;
#[cfg(test)]
mod tests;
pub mod transport;
