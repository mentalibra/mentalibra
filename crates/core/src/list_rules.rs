//! Rules for lists.

use crate::{
    list::ListItem,
    list_draft::{ListDraft, ListEntry, ListItemDraft, ListItemEdit, ListProblem},
};

/// Most characters of a name, a text and a store.
const MAX_CHARS: usize = 200;

/// Most entries of a list that is copied.
const MAX_COPIED: usize = 1000;

/// Decides what may be saved as a list or an entry of it.
#[derive(Debug)]
pub struct ListRules;

impl ListRules {
    /// What is wrong with the draft, if anything is.
    pub fn check(draft: &ListDraft) -> Result<(), ListProblem> {
        Self::check_name(&draft.name)
    }

    pub fn check_name(name: &str) -> Result<(), ListProblem> {
        if name.trim().is_empty() {
            return Err(ListProblem::NameMissing);
        }
        check_length(name)
    }

    /// Another device can make a list of any length. One is enough.
    pub fn check_copy(original: &ListEntry) -> Result<(), ListProblem> {
        if original.items.len() > MAX_COPIED {
            return Err(ListProblem::TooManyItems);
        }
        Ok(())
    }

    pub fn check_item(draft: &ListItemDraft) -> Result<(), ListProblem> {
        if draft.text.trim().is_empty() {
            return Err(ListProblem::TextMissing);
        }
        check_length(&draft.text)?;
        draft.store.as_deref().map_or(Ok(()), check_length)
    }

    pub fn check_item_edit(edit: &ListItemEdit) -> Result<(), ListProblem> {
        Self::check_item(&edit.after)
    }

    /// Whether the entry is still to be done, here and not as a task.
    pub fn is_open(item: &ListItem) -> bool {
        item.done.is_none() && item.moved_at.is_none()
    }
}

/// Characters, not bytes: "ü" has two of them.
fn check_length(text: &str) -> Result<(), ListProblem> {
    if text.chars().count() > MAX_CHARS {
        Err(ListProblem::TextTooLong)
    } else {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        household::{MemberId, Timestamp},
        list::{ItemDone, ListKind},
        list_draft::test_data::{draft, item, list},
        visibility::Visibility,
    };

    #[test]
    fn a_list_needs_a_name_of_at_most_200_characters() {
        for (name, expected) in [
            ("Drugstore".to_owned(), Ok(())),
            ("ü".repeat(200), Ok(())),
            ("ü".repeat(201), Err(ListProblem::TextTooLong)),
            (" \t".to_owned(), Err(ListProblem::NameMissing)),
            (String::new(), Err(ListProblem::NameMissing)),
        ] {
            let draft = ListDraft {
                name,
                kind: ListKind::Topic,
                visibility: Visibility::Shared,
            };
            assert_eq!(ListRules::check(&draft), expected);
        }
    }

    #[test]
    fn only_a_list_of_usual_length_is_copied() {
        let check = |count| {
            ListRules::check_copy(&ListEntry {
                list: list(1),
                items: vec![item(1, 1); count],
                visibility: Visibility::Shared,
            })
        };
        assert_eq!(check(1000), Ok(()));
        assert_eq!(check(1001), Err(ListProblem::TooManyItems));
    }

    #[test]
    fn an_entry_needs_a_text_and_nothing_is_too_long() {
        let store = |store: String| ListItemDraft {
            store: Some(store),
            ..draft("Soap")
        };
        for (after, expected) in [
            (draft("Soap"), Ok(())),
            (draft(" "), Err(ListProblem::TextMissing)),
            (draft(&"ü".repeat(200)), Ok(())),
            (draft(&"ü".repeat(201)), Err(ListProblem::TextTooLong)),
            (store("ü".repeat(200)), Ok(())),
            (store("ü".repeat(201)), Err(ListProblem::TextTooLong)),
        ] {
            assert_eq!(ListRules::check_item(&after), expected);
            let before = draft("");
            let edit = ListItemEdit { before, after };
            assert_eq!(ListRules::check_item_edit(&edit), expected);
        }
    }

    #[test]
    fn an_entry_is_open_until_it_is_done_or_a_task() {
        let at = Timestamp { unix_millis: 9 };
        let by = MemberId::from_bytes([1; 16]);
        let open = item(1, 1);
        assert!(ListRules::is_open(&open));
        assert!(!ListRules::is_open(&ListItem {
            done: Some(ItemDone { at, by }),
            ..open.clone()
        }));
        assert!(!ListRules::is_open(&ListItem {
            moved_at: Some(at),
            ..open
        }));
    }
}
