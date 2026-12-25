//! Creating a list.

use crate::{
    household::ListId,
    list::HouseholdList,
    list_draft::{ListDraft, ListEntry},
    local_time::LocalTime,
};

/// Creates an empty list from a checked draft.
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
}

#[cfg(test)]
mod tests {
    use jiff::civil::date;

    use super::*;
    use crate::{household::Timestamp, list::ListKind, visibility::Visibility};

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
}
