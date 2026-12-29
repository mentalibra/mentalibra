//! Translates what resetting a list has changed between dialog and core.

use mentalibra_core::{
    household::{ItemId, MemberId, ResetId},
    list::{self, ItemDone},
};

use crate::dialog::{ListReset, ResetItem};

impl From<&list::ListReset> for ListReset {
    fn from(reset: &list::ListReset) -> Self {
        let items = reset.items.iter().map(|item| ResetItem {
            item_id: item.item_id.to_string(),
            done_at: item.done.at,
            done_by: item.done.by.to_string(),
        });
        Self {
            reset_id: reset.reset_id.to_string(),
            items: items.collect(),
        }
    }
}

/// The page hands back what it was given. Anything else is no reset.
impl From<ListReset> for Option<list::ListReset> {
    fn from(reset: ListReset) -> Self {
        let items = reset.items.iter().map(|item| {
            Some(list::ResetItem {
                item_id: ItemId::parse(&item.item_id)?,
                done: ItemDone {
                    at: item.done_at,
                    by: MemberId::parse(&item.done_by)?,
                },
            })
        });
        Some(list::ListReset {
            reset_id: ResetId::parse(&reset.reset_id)?,
            items: items.collect::<Option<_>>()?,
        })
    }
}
