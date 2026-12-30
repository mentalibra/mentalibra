//! Fetches entries from a former private area.

use std::collections::BTreeSet;

use automerge::{AutoCommit, ROOT, ReadDoc};

use crate::{
    area_schema as schema,
    document_fields::{child, copy_map, put, scalar, text},
    household::AreaDocument,
};

/// Everything that a person enters. Settings, the personal sheet and what the
/// area is stay behind.
const ENTRIES: [&str; 4] = [
    schema::TASK,
    schema::EVENT,
    schema::LIST,
    schema::LIST_ITEM,
];

/// A private area with the entries that were missing.
#[derive(Debug)]
pub struct CopiedEntries {
    pub private: AreaDocument,
    pub entry_count: usize,
}

/// Copies the entries of a former private area into the present one. The two
/// have no history in common, so they cannot be merged.
#[derive(Debug)]
pub struct PrivateEntryCopy;

impl PrivateEntryCopy {
    /// Whatever is in one of the present areas stays as it is there: it may
    /// have changed or been shared since. So doing it twice does no harm.
    pub fn copy(
        former: &AreaDocument,
        mut private: AreaDocument,
        family: &AreaDocument,
    ) -> CopiedEntries {
        // A list item and the task it became have the same identifier.
        let present: BTreeSet<_> = [&private, family]
            .into_iter()
            .flat_map(|area| area.document.keys(ROOT))
            .filter_map(|key| ENTRIES.iter().find_map(|kind| find_entry_id(kind, &key)))
            .collect();
        let mut copied = BTreeSet::new();
        for kind in ENTRIES {
            for key in former.document.keys(ROOT) {
                let missing = find_entry_id(kind, &key).filter(|id| !present.contains(id));
                let Some(entry_id) = missing else { continue };
                // The list may have been shared since. Then nobody would ever
                // see the item here.
                if kind == schema::LIST_ITEM && !has_list_of(&private.document, former, &key) {
                    continue;
                }
                copy_value(&former.document, &mut private.document, &key);
                copied.insert((kind, entry_id));
            }
        }
        CopiedEntries {
            private,
            entry_count: copied.len(),
        }
    }
}

/// Each field of an event is a value of its own.
fn find_entry_id(kind: &str, key: &str) -> Option<String> {
    let id = key.strip_prefix(kind)?.split(':').next()?;
    Some(id.to_owned())
}

fn has_list_of(document: &AutoCommit, former: &AreaDocument, item: &str) -> bool {
    child(&former.document, &ROOT, item)
        .and_then(|item| text(&former.document, &item, schema::LIST_ID))
        .is_some_and(|list_id| {
            child(document, &ROOT, &format!("{}{list_id}", schema::LIST)).is_some()
        })
}

/// Also what this app does not know.
fn copy_value(from: &AutoCommit, to: &mut AutoCommit, key: &str) {
    if let Some(map) = child(from, &ROOT, key) {
        copy_map(from, &map, to, key);
    } else if let Some(value) = scalar(from, &ROOT, key) {
        put(to, &ROOT, key, value);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        event::test_data::full_event,
        event_document_mapper::EventDocumentMapper,
        event_draft::{EventEntry, EventVisibility},
        household::{Area, AreaId, MemberId, Timestamp},
        household_document_mapper::{HouseholdDocumentMapper, test_data::founding_documents},
        list::HouseholdList,
        list_document_mapper::ListDocumentMapper,
        list_draft::test_data as lists,
        task::Task,
        task_document_mapper::TaskDocumentMapper,
        task_draft::test_data::task_entry,
        visibility::Visibility,
    };

    const PRIVATE: Visibility = Visibility::Private;

    fn empty() -> AreaDocument {
        let area = Area {
            area_id: AreaId::from_bytes([0xa1; 16]),
            member_id: MemberId::from_bytes([0xcc; 16]),
        };
        HouseholdDocumentMapper::write_private_document(&area, Timestamp { unix_millis: 5 })
    }

    fn family() -> AreaDocument {
        founding_documents().remove(0)
    }

    fn task() -> Task {
        task_entry(21, PRIVATE).task
    }

    fn event() -> EventEntry {
        EventEntry {
            event: full_event(),
            visibility: EventVisibility::BusyOnly,
        }
    }

    /// Two lists, the first one with two items, and one of everything else.
    fn full() -> AreaDocument {
        let mut area = TaskDocumentMapper::write(empty(), &task());
        area = EventDocumentMapper::write(area, &event());
        for number in [1, 2] {
            area = ListDocumentMapper::write(area, &lists::list(number));
        }
        for number in [11, 12] {
            area = ListDocumentMapper::write_item(area, &lists::item(1, number));
        }
        area
    }

    fn copy(former: &AreaDocument, private: AreaDocument, family: &AreaDocument) -> CopiedEntries {
        PrivateEntryCopy::copy(former, private, family)
    }

    #[test]
    fn everything_that_was_entered_comes_back() {
        let mut former = full();
        put(&mut former.document, &ROOT, schema::PERSONAL_SHEET, vec![1]);
        let copied = copy(&former, empty(), &family());
        assert_eq!(copied.entry_count, 6);
        let private = copied.private;
        assert_eq!(TaskDocumentMapper::list(&private, PRIVATE)[0].task, task());
        assert_eq!(EventDocumentMapper::list(&private, PRIVATE), [event()]);
        assert_eq!(
            ListDocumentMapper::list(&private, PRIVATE),
            ListDocumentMapper::list(&former, PRIVATE)
        );
        let sheet = scalar(&private.document, &ROOT, schema::PERSONAL_SHEET);
        assert!(sheet.is_none(), "the lost key does not count any more");
        let owner = |area| HouseholdDocumentMapper::find_private_owner(area);
        assert_eq!(owner(&private), owner(&empty()));
    }

    #[test]
    fn what_is_there_stays_and_a_second_time_changes_nothing() {
        let renamed = Task {
            title: "Changed since".into(),
            ..task()
        };
        let private = TaskDocumentMapper::write(empty(), &renamed);
        let copied = copy(&full(), private, &family());
        assert_eq!(copied.entry_count, 5);
        let tasks = TaskDocumentMapper::list(&copied.private, PRIVATE);
        assert_eq!(tasks[0].task, renamed);
        let mut once = copied.private;
        let heads = once.document.get_heads();
        let mut twice = copy(&full(), once, &family());
        assert_eq!(twice.entry_count, 0);
        assert_eq!(twice.private.document.get_heads(), heads);
    }

    #[test]
    fn what_was_shared_since_is_not_private_again() {
        let mut family = TaskDocumentMapper::write(family(), &task());
        family = EventDocumentMapper::write(
            family,
            &EventEntry {
                visibility: EventVisibility::Shared,
                ..event()
            },
        );
        let list = lists::list(1);
        family = ListDocumentMapper::write(family, &list);
        family = ListDocumentMapper::write_item(family, &lists::item(1, 11));
        let copied = copy(&full(), empty(), &family);
        // Only the second list. Nobody would see the other item.
        assert_eq!(copied.entry_count, 1);
        let left = ListDocumentMapper::list(&copied.private, PRIVATE);
        let left: Vec<HouseholdList> = left.into_iter().map(|entry| entry.list).collect();
        assert_eq!(left, [lists::list(2)]);
        let keys = copied.private.document.keys(ROOT);
        assert_eq!(
            keys.filter(|key| key.starts_with(schema::LIST_ITEM))
                .count(),
            0
        );
    }

    #[test]
    fn a_missing_item_comes_back_to_its_list() {
        let private = ListDocumentMapper::write(empty(), &lists::list(1));
        let copied = copy(&full(), private, &family());
        let entries = ListDocumentMapper::list(&copied.private, PRIVATE);
        let mut items = entries.iter().map(|entry| entry.items.len());
        assert_eq!(items.next(), Some(2));
    }
}
