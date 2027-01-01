//! Creating an entry of a list.

use crate::{
    household::ItemId,
    list::{HouseholdList, ListItem},
    list_draft::ListItemDraft,
    local_time::LocalTime,
};

/// Creates an open entry from a checked draft.
#[derive(Debug)]
pub struct ListItemFactory;

impl ListItemFactory {
    pub fn create(
        list: &HouseholdList,
        draft: ListItemDraft,
        item_id: ItemId,
        local_time: &LocalTime,
    ) -> ListItem {
        ListItem {
            item_id,
            list_id: list.list_id,
            text: draft.text,
            store: draft.store,
            urgency: draft.urgency,
            done: None,
            moved_at: None,
            reset_id: None,
            created_at: local_time.now,
        }
    }
}

#[cfg(test)]
mod tests {
    use jiff::civil::date;

    use super::*;
    use crate::{
        household::Timestamp,
        list::Urgency,
        list_draft::test_data::{item, list},
    };

    #[test]
    fn a_new_entry_is_open_and_as_typed() {
        let local_time = LocalTime {
            now: Timestamp { unix_millis: 5 },
            today: date(2026, 12, 25),
            time_zone: "Europe/Berlin".into(),
        };
        let draft = ListItemDraft {
            text: "Soap".into(),
            store: Some("Rossmann".into()),
            urgency: Some(Urgency::Soon),
        };
        let expected = ListItem {
            text: "Soap".into(),
            store: Some("Rossmann".into()),
            urgency: Some(Urgency::Soon),
            created_at: local_time.now,
            ..item(1, 2)
        };
        let item_id = ItemId::from_bytes([2; 16]);
        let created = ListItemFactory::create(&list(1), draft, item_id, &local_time);
        assert_eq!(created, expected);
    }
}
