//! Installation, supervision, and transaction lifecycle.

#![forbid(unsafe_code)]

pub mod artifact;
pub mod candidate;
pub mod command;
pub mod context;
pub mod deployment;
pub mod encoded;
pub mod generation;
pub mod native;
pub mod owned_files;
pub mod projection;
pub mod records;
pub mod runtime_spec;
pub mod system_tools;
pub mod transaction;
pub mod watchdog;
