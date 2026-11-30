//! High-level suspended launch, injection orchestration, handshake waiting, and session lifecycle.

mod active;
mod launch;
mod wait;

pub use launch::{spawn_and_inject, spawn_and_inject_with_cancel};
