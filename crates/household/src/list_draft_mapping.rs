//! Turns what a page sends about a list into a draft, and back.

use mentalibra_core::{
    list::ListItem,
    list_draft::{ListDraft, ListItemDraft, ListItemEdit},
};

use crate::dialog::{ItemEditInput, ItemInput, ListInput};

/// More than this app ever saves. Another one may have written more.
const SHOWN_CHARS: usize = 200;

/// Spaces around the name are left out.
impl From<ListInput> for ListDraft {
    fn from(input: ListInput) -> Self {
        Self {
            name: input.name.trim().to_owned(),
            kind: input.kind,
            visibility: input.visibility,
        }
    }
}

/// Spaces at both ends are left out. A store without a name is none.
impl From<ItemInput> for ListItemDraft {
    fn from(input: ItemInput) -> Self {
        let store = input.store.map(|store| store.trim().to_owned());
        Self {
            text: input.text.trim().to_owned(),
            store: store.filter(|store| !store.is_empty()),
            urgency: input.urgency,
        }
    }
}

impl From<ItemEditInput> for ListItemEdit {
    fn from(input: ItemEditInput) -> Self {
        Self {
            before: input.before.into(),
            after: input.after.into(),
        }
    }
}

/// What the page shows and the form begins with.
impl From<&ListItem> for ItemInput {
    fn from(item: &ListItem) -> Self {
        Self {
            text: shorten(&item.text),
            store: item.store.as_deref().map(shorten),
            urgency: item.urgency,
        }
    }
}

/// So that nothing another device sent can slow the page down.
pub fn shorten(text: &str) -> String {
    text.chars().take(SHOWN_CHARS).collect()
}

#[cfg(test)]
mod tests {
    use mentalibra_core::list::Urgency;

    use super::*;

    #[test]
    fn spaces_around_what_was_typed_are_left_out() {
        for (store, expected) in [
            (None, None),
            (Some("  "), None),
            (Some(" Rossmann "), Some("Rossmann".to_owned())),
        ] {
            let input = ItemInput {
                text: " Hand soap ".into(),
                store: store.map(Into::into),
                urgency: Some(Urgency::Soon),
            };
            let draft = ListItemDraft {
                text: "Hand soap".into(),
                store: expected,
                urgency: Some(Urgency::Soon),
            };
            assert_eq!(ListItemDraft::from(input), draft);
        }
    }

    #[test]
    fn a_very_long_text_is_shown_in_part() {
        assert_eq!(shorten(&"ü".repeat(200)), "ü".repeat(200));
        assert_eq!(shorten(&"ü".repeat(1_000_000)), "ü".repeat(200));
    }
}
