//! Days that are marked at an event, each as a field of its own.

use std::collections::BTreeSet;

use automerge::{ROOT, ScalarValue};
use jiff::civil::Date;

use crate::{
    area_schema as schema,
    document_fields::values,
    edited_value::{edit, edited_in},
    entry_fields::EntryFields,
    household::{AreaDocument, EventId},
};

/// Reads and compares such days. The name of each field ends with the day, so
/// that devices can mark different days at the same time.
#[derive(Debug)]
pub(crate) struct DayMarks;

impl DayMarks {
    /// Also those that one device took away while another one marked them: that
    /// one may have put an event of its own there.
    pub fn read(area: &AreaDocument, event_id: EventId, mark: &str) -> BTreeSet<Date> {
        let prefix = format!("{}{mark}", schema::event_prefix(event_id));
        let days = EntryFields::read(&area.document, &prefix).into_keys();
        let is_marked = |day: &String| {
            values(&area.document, &ROOT, &format!("{prefix}{day}"))
                .any(|(value, _)| edited_in(value.as_str().unwrap_or_default()) == Some(true))
        };
        days.filter(is_marked)
            .filter_map(|day| day.parse().ok())
            .collect()
    }

    /// The fields to write. A day that is not marked any more stays as such:
    /// a removal would lose against whatever another device does.
    pub fn find_changes(
        mark: &str,
        stored: &BTreeSet<Date>,
        wanted: &BTreeSet<Date>,
    ) -> Vec<(String, Option<ScalarValue>)> {
        let days = stored.symmetric_difference(wanted);
        days.map(|day| (format!("{mark}{day}"), Some(edit(&wanted.contains(day)))))
            .collect()
    }
}
