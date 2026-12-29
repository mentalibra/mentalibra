//! Changing an entry of a list.

use std::collections::BTreeMap;

use crate::{
    household::{MemberId, ResetId},
    list::{ItemDone, ListItem, ListReset, ResetItem},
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
            reset_id: None,
            ..item
        }
    }

    /// The entry open again, also if it became a task. The task stays.
    pub fn uncheck(item: ListItem) -> ListItem {
        ListItem {
            done: None,
            moved_at: None,
            reset_id: None,
            ..item
        }
    }

    pub fn move_to_task(item: ListItem, local_time: &LocalTime) -> ListItem {
        ListItem {
            moved_at: Some(local_time.now),
            reset_id: None,
            ..item
        }
    }

    /// Those that were checked off, open again, and how they were before. What
    /// became a task stays one.
    pub fn reset(items: Vec<ListItem>, reset_id: ResetId) -> (Vec<ListItem>, ListReset) {
        let items = items.into_iter().filter(|item| item.moved_at.is_none());
        let (items, before) = items
            .filter_map(|item| {
                let (item_id, done) = (item.item_id, item.done?);
                let open = ListItem {
                    done: None,
                    reset_id: Some(reset_id),
                    ..item
                };
                Some((open, ResetItem { item_id, done }))
            })
            .unzip();
        let reset = ListReset {
            reset_id,
            items: before,
        };
        (items, reset)
    }

    /// Those that nobody has touched since, as they were before.
    pub fn undo_reset(items: Vec<ListItem>, reset: &ListReset) -> Vec<ListItem> {
        let before = reset
            .items
            .iter()
            .map(|before| (before.item_id, before.done));
        let before: BTreeMap<_, _> = before.collect();
        let is_untouched =
            |item: &ListItem| item.reset_id == Some(reset.reset_id) && ListRules::is_open(item);
        let items = items.into_iter().filter(is_untouched);
        let items = items.filter_map(|item| {
            Some(ListItem {
                done: Some(*before.get(&item.item_id)?),
                reset_id: None,
                ..item
            })
        });
        items.collect()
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

    const RESET: ResetId = ResetId::from_bytes([7; 16]);

    /// Entry 1 was checked off by Alex, 2 by Robin, 3 is a task and 4 open.
    fn packed() -> Vec<ListItem> {
        let done = |number, by| ListItemUpdate::check_off(item(1, number), by, &at(5));
        let task = ListItem {
            moved_at: Some(at(6).now),
            ..done(3, ALEX)
        };
        vec![done(1, ALEX), done(2, ROBIN), task, item(1, 4)]
    }

    #[test]
    fn a_reset_opens_what_was_checked_off() {
        let (items, reset) = ListItemUpdate::reset(packed(), RESET);
        let open = |number| ListItem {
            reset_id: Some(RESET),
            ..item(1, number)
        };
        assert_eq!(items, [open(1), open(2)]);
        let before = |number, by| ResetItem {
            item_id: item(1, number).item_id,
            done: ItemDone { at: at(5).now, by },
        };
        let expected = ListReset {
            reset_id: RESET,
            items: vec![before(1, ALEX), before(2, ROBIN)],
        };
        assert_eq!(reset, expected);
        let restored = ListItemUpdate::undo_reset(items, &reset);
        assert_eq!(restored, packed()[..2]);
    }

    #[test]
    fn what_somebody_touched_after_a_reset_stays() {
        let (items, reset) = ListItemUpdate::reset(packed(), RESET);
        let first = || items[0].clone();
        let checked = ListItemUpdate::check_off(first(), ROBIN, &at(9));
        let moved = ListItemUpdate::move_to_task(first(), &at(9));
        let (again, _) = ListItemUpdate::reset(vec![checked.clone()], ResetId::from_bytes([8; 16]));
        let undo = |item| ListItemUpdate::undo_reset(vec![item], &reset);
        assert_eq!(undo(ListItemUpdate::uncheck(checked.clone())), []);
        assert_eq!(undo(checked), []);
        assert_eq!(undo(moved), []);
        assert_eq!(undo(again[0].clone()), []);
        // An older app leaves the mark of the reset where it is.
        let by_older_app = ListItem {
            done: reset.items[1].done.into(),
            ..first()
        };
        assert_eq!(undo(by_older_app), []);
        // It came to the list from elsewhere.
        let foreign = ListItem {
            reset_id: Some(RESET),
            ..item(1, 9)
        };
        assert_eq!(undo(foreign), []);
        assert_eq!(undo(first()).len(), 1);
    }

    #[test]
    fn whatever_somebody_does_ends_the_reset() {
        let (items, _) = ListItemUpdate::reset(packed(), RESET);
        let item = || items[0].clone();
        for touched in [
            ListItemUpdate::check_off(item(), ALEX, &at(9)),
            ListItemUpdate::uncheck(item()),
            ListItemUpdate::move_to_task(item(), &at(9)),
        ] {
            assert_eq!(touched.reset_id, None);
        }
    }
}
