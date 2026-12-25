//! Finding lists and their entries among those of an area.

use crate::{
    household::{ItemId, ListId},
    list_draft::{ItemEntry, ListEntry},
};

/// Looks through lists.
#[derive(Debug)]
pub struct ListEntries;

impl ListEntries {
    pub fn find(entries: Vec<ListEntry>, list_id: ListId) -> Option<ListEntry> {
        let mut entries = entries.into_iter();
        entries.find(|entry| entry.list.list_id == list_id)
    }

    /// The lists that are not in the trash.
    pub fn list_active(mut entries: Vec<ListEntry>) -> Vec<ListEntry> {
        entries.retain(|entry| entry.list.trashed_at.is_none());
        entries
    }

    pub fn find_item(entries: Vec<ListEntry>, item_id: ItemId) -> Option<ItemEntry> {
        let mut items = Self::list_items(entries).into_iter();
        items.find(|entry| entry.item.item_id == item_id)
    }

    /// Every entry on its own.
    pub fn list_items(entries: Vec<ListEntry>) -> Vec<ItemEntry> {
        entries
            .into_iter()
            .flat_map(|entry| {
                let ListEntry {
                    list,
                    items,
                    visibility,
                } = entry;
                items.into_iter().map(move |item| ItemEntry {
                    item,
                    list_name: list.name.clone(),
                    visibility,
                })
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        household::Timestamp,
        list::HouseholdList,
        list_draft::test_data::{item, list},
        visibility::Visibility,
    };

    fn entries() -> Vec<ListEntry> {
        let entry = |number, visibility| ListEntry {
            list: list(number),
            items: vec![item(number, 10 * number), item(number, 10 * number + 1)],
            visibility,
        };
        vec![entry(1, Visibility::Shared), entry(2, Visibility::Private)]
    }

    #[test]
    fn a_list_is_found_by_its_identifier() {
        let find = |number| ListEntries::find(entries(), ListId::from_bytes([number; 16]));
        assert_eq!(find(2), Some(entries().remove(1)));
        assert_eq!(find(3), None);
    }

    #[test]
    fn an_entry_is_found_in_whichever_list_it_is() {
        let find = |number| ListEntries::find_item(entries(), ItemId::from_bytes([number; 16]));
        let expected = ItemEntry {
            item: item(2, 21),
            list_name: "List 2".into(),
            visibility: Visibility::Private,
        };
        assert_eq!(find(21), Some(expected));
        assert_eq!(find(30), None);
    }

    #[test]
    fn a_list_in_the_trash_is_not_active() {
        let mut entries = entries();
        entries[0].list = HouseholdList {
            trashed_at: Some(Timestamp { unix_millis: 9 }),
            ..list(1)
        };
        let active = ListEntries::list_active(entries.clone());
        assert_eq!(active, entries[1..]);
    }
}
