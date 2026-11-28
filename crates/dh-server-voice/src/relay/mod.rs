//! Hardened pure-Rust DHV2 zero-extra-port server voice relay state machine.

pub mod endpoint;
pub mod engine;

pub use endpoint::is_valid_server_uid;
