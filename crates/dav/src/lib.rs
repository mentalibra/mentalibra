//! Reads calendars from the internet and wakes phones. Sync with CalDAV/CardDAV (e.g.
//! mailbox.org) and IMAP come later.

pub mod feed_file;
mod i_calendar_codec;
mod i_calendar_events;
mod i_calendar_rule_conversion;
pub mod server_address_rules;
pub mod wake_provider;
mod web_agent;
pub mod web_file_provider;
