//! Finding events among those of all open areas.

use std::collections::BTreeSet;

use crate::{
    event_draft::{EventEntry, EventVisibility},
    household::EventId,
};

/// Looks through the events of several areas.
#[derive(Debug)]
pub struct EventEntries;

impl EventEntries {
    pub fn find(entries: Vec<EventEntry>, event_id: EventId) -> Option<EventEntry> {
        let mut entries = entries.into_iter();
        entries.find(|entry| entry.event.event_id == event_id)
    }

    /// Keeps each event once, and the private version of one that is in two
    /// areas, like those of tasks.
    pub fn remove_duplicates(mut entries: Vec<EventEntry>) -> Vec<EventEntry> {
        let is_private = |entry: &EventEntry| entry.visibility != EventVisibility::Shared;
        let private: BTreeSet<_> = entries
            .iter()
            .filter(|entry| is_private(entry))
            .map(|entry| entry.event.event_id)
            .collect();
        entries.retain(|entry| is_private(entry) || !private.contains(&entry.event.event_id));
        entries
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::event::{Event, test_data::plain_event};

    fn entry(number: u8, visibility: EventVisibility) -> EventEntry {
        EventEntry {
            event: Event {
                event_id: EventId::from_bytes([number; 16]),
                ..plain_event()
            },
            visibility,
        }
    }

    #[test]
    fn an_event_is_found_by_its_identifier() {
        let entries = [1, 2].map(|number| entry(number, EventVisibility::Shared));
        let find = |number| EventEntries::find(entries.to_vec(), EventId::from_bytes([number; 16]));
        assert_eq!(find(2), Some(entries[1].clone()));
        assert_eq!(find(3), None);
    }

    #[test]
    fn the_private_version_of_an_event_counts() {
        for visibility in [EventVisibility::Private, EventVisibility::BusyOnly] {
            let private = entry(1, visibility);
            let other = entry(2, EventVisibility::Shared);
            let shared = entry(1, EventVisibility::Shared);
            let entries = vec![shared, private.clone(), other.clone()];
            assert_eq!(EventEntries::remove_duplicates(entries), [private, other]);
        }
    }
}
