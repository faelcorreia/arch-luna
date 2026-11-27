//! The library side of Luna: the config, the core and the effect owners. `main.rs` wires them to the drawing bridge;
//! the integration tests (`tests/`) use the owners directly (the vault, in `tests/vault_openssl.rs`).

pub mod adapters;
pub mod config;
pub mod core;
