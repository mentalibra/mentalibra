//! Translates between sealed entries and the document of the background area.

use automerge::ROOT;

use crate::{
    area_schema as schema,
    document_fields::values,
    entry_fields::EntryFields,
    household::{AreaDocument, InboxEntryId},
    inbox::{InboxContent, SealedEntry},
    inbox_codec::InboxCodec,
};

/// Writes, reads and removes what waits in the inbox: one entry for each file
/// of a server.
#[derive(Debug)]
pub struct InboxDocumentMapper;

impl InboxDocumentMapper {
    /// Replaces what waited for the same file. If another device takes over
    /// and removes the old one at the same time, the new one stays.
    pub fn write(mut area: AreaDocument, entries: &[SealedEntry]) -> AreaDocument {
        for entry in entries {
            let sealed = InboxCodec::encode_entry(entry);
            let sealed = (schema::SEALED.to_owned(), Some(sealed.into()));
            let prefix = schema::inbox_prefix(entry.entry_id);
            EntryFields::write(&mut area.document, &prefix, [sealed]);
        }
        area
    }

    /// Several of the same file, if several devices wrote one at the same
    /// time: only the server knows which version is the newest. Without what
    /// only a newer app can read.
    pub fn list(area: &AreaDocument) -> Vec<SealedEntry> {
        EntryFields::list_ids(&area.document, schema::INBOX)
            .iter()
            .filter_map(|id| InboxEntryId::parse(id))
            .flat_map(|entry_id| find_all(area, entry_id).into_iter().flatten())
            .collect()
    }

    /// Removes what was taken over. If anything but these versions waits for
    /// the same file now, all of it stays.
    pub fn remove(mut area: AreaDocument, taken_over: &[InboxContent]) -> AreaDocument {
        for InboxContent { entry_id, .. } in taken_over {
            let is_taken_over = |entry: &Option<SealedEntry>| {
                let mut contents = taken_over.iter();
                entry.as_ref().is_some_and(|entry| {
                    contents.any(|content| {
                        content.entry_id == *entry_id
                            && content.source == entry.source
                            && content.state == entry.state
                    })
                })
            };
            if find_all(&area, *entry_id).iter().all(is_taken_over) {
                let prefix = schema::inbox_prefix(*entry_id);
                EntryFields::remove(&mut area.document, &prefix);
            }
        }
        area
    }
}

/// `None` for each one that is unreadable.
fn find_all(area: &AreaDocument, entry_id: InboxEntryId) -> Vec<Option<SealedEntry>> {
    let key = format!("{}{}", schema::inbox_prefix(entry_id), schema::SEALED);
    values(&area.document, &ROOT, &key)
        .map(|(value, _)| InboxCodec::decode_entry(entry_id, value.as_bytes()?))
        .collect()
}

#[cfg(test)]
mod tests {
    use automerge::{AutoCommit, transaction::Transactable};

    use super::*;
    use crate::{
        household::AreaId,
        inbox::{ObjectState, test_data::*},
    };

    fn area() -> AreaDocument {
        AreaDocument {
            area_id: AreaId::from_bytes([1; 16]),
            document: AutoCommit::new(),
        }
    }

    fn write(area: AreaDocument, state: ObjectState) -> AreaDocument {
        InboxDocumentMapper::write(area, &[sealed_entry(state)])
    }

    /// What waits after two devices did something at the same time.
    fn at_once(
        mut area: AreaDocument,
        one: impl FnOnce(AreaDocument) -> AreaDocument,
        other: impl FnOnce(AreaDocument) -> AreaDocument,
    ) -> AreaDocument {
        let fork = AreaDocument {
            area_id: area.area_id,
            document: area.document.fork(),
        };
        let mut one = one(area);
        one.document.merge(&mut other(fork).document).unwrap();
        one
    }

    fn remove(area: AreaDocument, state: ObjectState) -> AreaDocument {
        InboxDocumentMapper::remove(area, &[inbox_content(state)])
    }

    fn states(area: &AreaDocument) -> Vec<ObjectState> {
        let entries = InboxDocumentMapper::list(area).into_iter();
        let mut states: Vec<_> = entries.map(|entry| entry.state).collect();
        states.sort_by_key(|state| format!("{state:?}"));
        states
    }

    #[test]
    fn an_entry_waits_until_it_is_replaced_or_removed() {
        let mut other = sealed_entry(present("other"));
        other.entry_id = InboxEntryId::from_bytes([0x1f; 16]);
        let both = [sealed_entry(present("v1")), other.clone()];
        let area = InboxDocumentMapper::write(area(), &both);
        assert_eq!(InboxDocumentMapper::list(&area), both);

        let area = write(area, ObjectState::Gone);
        let both = [sealed_entry(ObjectState::Gone), other.clone()];
        assert_eq!(InboxDocumentMapper::list(&area), both);

        let area = remove(area, ObjectState::Gone);
        assert_eq!(InboxDocumentMapper::list(&area), [other]);
    }

    #[test]
    fn only_the_version_that_was_taken_over_is_removed() {
        let area = write(area(), present("v2"));
        let area = remove(area, present("v1"));
        assert_eq!(states(&area), [present("v2")]);

        let mut elsewhere = inbox_content(present("v2"));
        elsewhere.source = crate::event::EventSource::Unknown;
        let mut other_file = inbox_content(present("v2"));
        other_file.entry_id = InboxEntryId::from_bytes([0x1f; 16]);
        // Its own version waits no more.
        let own = inbox_content(present("v1"));
        let taken_over = [elsewhere, other_file, own];
        let area = InboxDocumentMapper::remove(area, &taken_over);
        assert_eq!(states(&area), [present("v2")]);
    }

    #[test]
    fn a_new_version_survives_that_the_old_one_is_removed_at_the_same_time() {
        for swapped in [false, true] {
            let replace = |area| write(area, present("v2"));
            let take_over = |area| remove(area, present("v1"));
            let area = write(area(), present("v1"));
            let area = if swapped {
                at_once(area, take_over, replace)
            } else {
                at_once(area, replace, take_over)
            };
            assert_eq!(states(&area), [present("v2")]);
        }
    }

    /// Fetched again, because the entry was damaged.
    #[test]
    fn the_same_version_written_again_survives_a_removal_too() {
        let area = write(area(), present("v1"));
        let area = at_once(
            area,
            |area| write(area, present("v1")),
            |area| remove(area, present("v1")),
        );
        assert_eq!(states(&area), [present("v1")]);
    }

    #[test]
    fn two_versions_written_at_the_same_time_both_wait() {
        let area = at_once(
            area(),
            |area| write(area, present("v1")),
            |area| write(area, ObjectState::Gone),
        );
        let both = [ObjectState::Gone, present("v1")];
        assert_eq!(states(&area), both);
        // Nobody has seen the other one yet.
        let area = remove(area, present("v1"));
        assert_eq!(states(&area), both);
        let taken_over = both.map(inbox_content);
        let area = InboxDocumentMapper::remove(area, &taken_over);
        assert_eq!(states(&area), []);
    }

    #[test]
    fn what_a_newer_app_wrote_is_skipped_and_stays() {
        let key = format!("{}{}", schema::inbox_prefix(ENTRY_ID), schema::SEALED);
        for value in [automerge::ScalarValue::from(vec![9]), "newer".into()] {
            let mut newer = area();
            newer.document.put(ROOT, &key, value).unwrap();
            assert_eq!(states(&newer), []);
            let area = at_once(newer, |area| area, |area| area);
            let area = remove(area, present("v1"));
            assert!(!EntryFields::list_ids(&area.document, schema::INBOX).is_empty());
        }
        let mut stray = area();
        stray.document.put(ROOT, "inbox:nobody:sealed", 1).unwrap();
        assert_eq!(states(&stray), []);
    }
}
