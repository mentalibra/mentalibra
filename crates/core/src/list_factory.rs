//! Creating a list.

use crate::{
    household::{ItemId, ListId, Timestamp},
    list::{HouseholdList, ListItem},
    list_draft::{ListDraft, ListEntry},
    local_time::LocalTime,
};

/// Creates a list from a checked draft or from another list.
#[derive(Debug)]
pub struct ListFactory;

impl ListFactory {
    pub fn create(draft: ListDraft, list_id: ListId, local_time: &LocalTime) -> ListEntry {
        ListEntry {
            list: HouseholdList {
                list_id,
                name: draft.name,
                kind: draft.kind,
                created_at: local_time.now,
                trashed_at: None,
            },
            items: Vec::new(),
            visibility: draft.visibility,
        }
    }

    /// The same entries once more, all open and in the same order. It stays
    /// where the other list is, so that nothing private is shared by accident.
    /// Needs an identifier for each entry.
    pub fn copy(
        original: ListEntry,
        name: String,
        list_id: ListId,
        item_ids: Vec<ItemId>,
        local_time: &LocalTime,
    ) -> ListEntry {
        let mut items = original.items;
        items.sort_by_key(|item| (item.created_at, item.item_id));
        let items = (0..).zip(items.into_iter().zip(item_ids));
        let items = items.map(|(place, (item, item_id))| ListItem {
            item_id,
            list_id,
            done: None,
            moved_at: None,
            reset_id: None,
            created_at: Timestamp {
                unix_millis: local_time.now.unix_millis + place,
            },
            ..item
        });
        ListEntry {
            items: items.collect(),
            list: HouseholdList {
                list_id,
                name,
                created_at: local_time.now,
                trashed_at: None,
                ..original.list
            },
            visibility: original.visibility,
        }
    }
}

#[cfg(test)]
mod tests {
    use jiff::civil::date;

    use super::*;
    use crate::{
        household::{MemberId, ResetId},
        list::{ItemDone, ListKind, Urgency},
        list_draft::test_data::{item, list},
        visibility::Visibility,
    };

    #[test]
    fn a_new_list_is_empty_and_as_typed() {
        let list_id = ListId::from_bytes([3; 16]);
        let now = Timestamp { unix_millis: 5 };
        let local_time = LocalTime {
            now,
            today: date(2026, 12, 25),
            time_zone: "Europe/Berlin".into(),
        };
        let draft = ListDraft {
            name: "Drugstore".into(),
            kind: ListKind::Shopping,
            visibility: Visibility::Private,
        };
        let expected = ListEntry {
            list: HouseholdList {
                list_id,
                name: "Drugstore".into(),
                kind: ListKind::Shopping,
                created_at: now,
                trashed_at: None,
            },
            items: Vec::new(),
            visibility: Visibility::Private,
        };
        assert_eq!(ListFactory::create(draft, list_id, &local_time), expected);
    }

    #[test]
    fn a_copy_has_the_same_entries_in_the_same_order_all_open() {
        let at = |unix_millis| Timestamp { unix_millis };
        let local_time = LocalTime {
            now: at(50),
            today: date(2026, 12, 25),
            time_zone: "Europe/Berlin".into(),
        };
        let by = MemberId::from_bytes([1; 16]);
        let packed = ListItem {
            store: Some("Rossmann".into()),
            urgency: Some(Urgency::Soon),
            done: Some(ItemDone { at: at(9), by }),
            moved_at: Some(at(9)),
            reset_id: Some(ResetId::from_bytes([1; 16])),
            created_at: at(9),
            ..item(1, 10)
        };
        let original = ListEntry {
            list: HouseholdList {
                trashed_at: Some(at(9)),
                ..list(1)
            },
            items: vec![packed.clone(), item(1, 12), item(1, 11)],
            visibility: Visibility::Private,
        };
        let item_ids = [21, 22, 23].map(|number| ItemId::from_bytes([number; 16]));
        let list_id = ListId::from_bytes([2; 16]);
        let name = "Baltic Sea".to_owned();
        let copy = ListFactory::copy(
            original,
            name.clone(),
            list_id,
            item_ids.into(),
            &local_time,
        );
        let copied = |number, text: &str, millis| ListItem {
            text: text.into(),
            created_at: at(millis),
            ..item(2, number)
        };
        let expected = ListEntry {
            list: HouseholdList {
                name,
                created_at: at(50),
                ..list(2)
            },
            items: vec![
                copied(21, "Item 11", 50),
                copied(22, "Item 12", 51),
                ListItem {
                    store: packed.store,
                    urgency: packed.urgency,
                    ..copied(23, "Item 10", 52)
                },
            ],
            visibility: Visibility::Private,
        };
        assert_eq!(copy, expected);
    }
}
