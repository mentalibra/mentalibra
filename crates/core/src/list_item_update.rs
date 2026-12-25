//! Changing an entry of a list.

use crate::{
    household::MemberId,
    list::{ItemDone, ListItem},
    list_draft::ListItemEdit,
    list_rules::ListRules,
    local_time::LocalTime,
};

/// Brings a decision into an existing entry.
#[derive(Debug)]
pub struct ListItemUpdate;

impl ListItemUpdate {
    /// Brings in what differs between the two drafts. Everything else stays as
    /// it is by now.
    pub fn apply(mut item: ListItem, edit: ListItemEdit) -> ListItem {
        let ListItemEdit { before, after } = edit;
        if before.text != after.text {
            item.text = after.text;
        }
        if before.store != after.store {
            item.store = after.store;
        }
        if before.urgency != after.urgency {
            item.urgency = after.urgency;
        }
        item
    }

    /// An entry that is done or a task already stays as it is.
    pub fn check_off(item: ListItem, me: MemberId, local_time: &LocalTime) -> ListItem {
        if !ListRules::is_open(&item) {
            return item;
        }
        ListItem {
            done: Some(ItemDone {
                at: local_time.now,
                by: me,
            }),
            ..item
        }
    }

    /// The entry open again, also if it became a task. The task stays.
    pub fn uncheck(item: ListItem) -> ListItem {
        ListItem {
            done: None,
            moved_at: None,
            ..item
        }
    }

    pub fn move_to_task(item: ListItem, local_time: &LocalTime) -> ListItem {
        ListItem {
            moved_at: Some(local_time.now),
            ..item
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
        list_draft::{ListItemDraft, test_data::item},
    };

    const ALEX: MemberId = MemberId::from_bytes([1; 16]);
    const ROBIN: MemberId = MemberId::from_bytes([2; 16]);

    fn at(unix_millis: i64) -> LocalTime {
        LocalTime {
            now: Timestamp { unix_millis },
            today: date(2026, 12, 25),
            time_zone: "UTC".into(),
        }
    }

    #[test]
    fn an_edit_changes_only_what_differs() {
        let draft = |text: &str, store: &str, urgency| ListItemDraft {
            text: text.into(),
            store: Some(store.into()),
            urgency: Some(urgency),
        };
        // Somebody else changed all of it since the form was opened.
        let now = ListItem {
            text: "Hand soap".into(),
            store: None,
            urgency: None,
            ..item(1, 1)
        };
        let before = draft("Soap", "Rossmann", Urgency::Soon);
        for (after, expected) in [
            (before.clone(), now.clone()),
            (
                draft("Shampoo", "Rossmann", Urgency::Soon),
                ListItem {
                    text: "Shampoo".into(),
                    ..now.clone()
                },
            ),
            (
                draft("Soap", "Rewe", Urgency::Soon),
                ListItem {
                    store: Some("Rewe".into()),
                    ..now.clone()
                },
            ),
            (
                draft("Soap", "Rossmann", Urgency::SomeTime),
                ListItem {
                    urgency: Some(Urgency::SomeTime),
                    ..now.clone()
                },
            ),
        ] {
            let before = before.clone();
            let edit = ListItemEdit { before, after };
            assert_eq!(ListItemUpdate::apply(now.clone(), edit), expected);
        }
    }

    #[test]
    fn checking_off_twice_keeps_the_first_time() {
        let done = ListItemUpdate::check_off(item(1, 1), ALEX, &at(5));
        let first = ItemDone {
            at: at(5).now,
            by: ALEX,
        };
        assert_eq!(done.done, Some(first));
        let again = ListItemUpdate::check_off(done.clone(), ROBIN, &at(9));
        assert_eq!(again, done);
        assert_eq!(ListItemUpdate::uncheck(done), item(1, 1));
    }

    #[test]
    fn an_entry_that_became_a_task_can_come_back() {
        let moved = ListItemUpdate::move_to_task(item(1, 1), &at(5));
        assert_eq!(moved.moved_at, Some(at(5).now));
        let tapped = ListItemUpdate::check_off(moved.clone(), ALEX, &at(9));
        assert_eq!(tapped, moved);
        assert_eq!(ListItemUpdate::uncheck(moved), item(1, 1));
    }
}
