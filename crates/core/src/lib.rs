//! Mentalibra core: data model, rule engine and fairness.
//!
//! This crate performs no I/O and contains no AI. Everything here must be
//! deterministic and run on every device, including cheap phones.

pub mod load;

/// Core version as shown in the app.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
