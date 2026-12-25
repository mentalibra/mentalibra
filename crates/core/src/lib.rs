//! Mentalibra core: data model, rule engine and fairness.
//!
//! This crate performs no I/O and contains no AI. Everything here must be
//! deterministic and run on every device, including cheap phones.

pub mod area_codec;
pub mod area_history;
pub mod area_merge;
mod area_schema;
pub mod busy_block_document_mapper;
pub mod busy_block_factory;
pub mod busy_blocks;
pub mod calendar_entries;
pub mod completion_factory;
pub mod completion_rules;
pub mod device_log;
pub mod device_log_codec;
pub mod device_log_merge;
pub mod device_log_order;
pub mod device_log_rules;
pub mod disputed_removals;
mod document_fields;
pub mod due_factory;
mod entry_fields;
pub mod event;
pub mod event_document_mapper;
pub mod event_draft;
pub mod event_entries;
pub mod event_factory;
pub mod event_placement;
mod event_problem_mapping;
pub mod event_rules;
mod event_schedule_factory;
mod event_time_codec;
pub mod event_update;
pub mod family_key_update_codec;
pub mod history_repair;
pub mod household;
pub mod household_document_mapper;
pub mod household_factory;
pub mod list;
pub mod list_document_mapper;
pub mod list_draft;
pub mod list_entries;
pub mod list_factory;
pub mod list_item_factory;
pub mod list_item_update;
pub mod list_rules;
pub mod list_update;
pub mod load;
pub mod local_time;
pub mod log_identifiers;
#[cfg(test)]
mod log_test_data;
mod occurrence_times;
pub mod person;
pub mod person_document_mapper;
pub mod person_factory;
pub mod person_rules;
pub mod person_update;
pub mod received_area_rules;
pub mod recovery_request_codec;
pub mod recurrence_schedule;
pub mod scheduled_items;
pub mod task;
pub mod task_completions;
pub mod task_document_mapper;
pub mod task_draft;
pub mod task_entries;
pub mod task_factory;
pub mod task_move;
pub mod task_occurrence;
pub mod task_occurrences;
mod task_problem_mapping;
pub mod task_rules;
pub mod task_update;
pub mod time_zone_conversion;
pub mod visibility;

/// Core version as shown in the app.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
