//! What the user typed about a list: plain data without behaviour.

use serde::Serialize;

use crate::{
    list::{HouseholdList, ListItem, ListKind, Urgency},
    visibility::Visibility,
};

/// A list as it was typed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ListDraft {
    pub name: String,
    pub kind: ListKind,
    pub visibility: Visibility,
}

/// An entry of a list as it was typed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ListItemDraft {
    pub text: String,
    pub store: Option<String>,
    pub urgency: Option<Urgency>,
}

/// What was changed about an entry on its form.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ListItemEdit {
    /// As the form showed it. Only what differs from it is changed.
    pub before: ListItemDraft,
    pub after: ListItemDraft,
}

/// Why a list or an entry cannot be saved with this input.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum ListProblem {
    NameMissing,
    TextMissing,
    /// The name, the text or the store.
    TextTooLong,
    /// The list is too long to copy.
    TooManyItems,
}

/// A list with its entries and the kind of area it is kept in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ListEntry {
    pub list: HouseholdList,
    pub items: Vec<ListItem>,
    pub visibility: Visibility,
}

/// An entry of a list, on its own.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ItemEntry {
    pub item: ListItem,
    pub list_name: String,
    pub visibility: Visibility,
}

#[cfg(test)]
pub(crate) mod test_data {
    use super::*;
    use crate::household::{ItemId, ListId, Timestamp};

    pub fn list(number: u8) -> HouseholdList {
        HouseholdList {
            list_id: ListId::from_bytes([number; 16]),
            name: format!("List {number}"),
            kind: ListKind::Shopping,
            created_at: Timestamp { unix_millis: 7 },
            trashed_at: None,
        }
    }

    /// An open entry with nothing but a text.
    pub fn item(list: u8, number: u8) -> ListItem {
        ListItem {
            item_id: ItemId::from_bytes([number; 16]),
            list_id: ListId::from_bytes([list; 16]),
            text: format!("Item {number}"),
            store: None,
            urgency: None,
            done: None,
            moved_at: None,
            reset_id: None,
            created_at: Timestamp { unix_millis: 8 },
        }
    }

    pub fn draft(text: &str) -> ListItemDraft {
        ListItemDraft {
            text: text.into(),
            store: None,
            urgency: None,
        }
    }
}
