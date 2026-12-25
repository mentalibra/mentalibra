//! Mentalibra core: data model, rule engine and fairness.
//!
//! This crate performs no I/O and contains no AI. Everything here must be
//! deterministic and run on every device, including cheap phones.

pub mod area_codec;
pub mod area_merge;
mod area_schema;
pub mod household;
pub mod household_document_mapper;
pub mod household_factory;
pub mod load;
pub mod received_area_rules;
pub mod recovery_request_codec;
pub mod recurrence_schedule;
pub mod task;
pub mod time_zone_conversion;

/// Core version as shown in the app.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
