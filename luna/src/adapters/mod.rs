//! Adapters: one module per effect. Each receives requests from core and sends events back.

pub mod applist;
pub mod audio;
pub mod bluetooth;
pub mod diag;
pub mod display;
pub mod moonlight;
pub mod netprobe;
pub mod power;
pub mod network;
pub mod timed;
pub mod vault;
