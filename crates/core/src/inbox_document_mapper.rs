//! Translates between sealed entries and the document of the background area.

use automerge::ROOT;

use crate::{
    area_schema as schema,
    document_fields::values,
    entry_fields::EntryFields,
    household::{AreaDocument, InboxEntryId},
    inbox::{SealedEntry, WaitingEntry},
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
    /// time: only the server knows which version is the newest.
    pub fn list(area: &AreaDocument) -> Vec<WaitingEntry> {
        EntryFields::list_ids(&area.document, schema::INBOX)
            .iter()
            .filter_map(|id| InboxEntryId::parse(id))
            .flat_map(|entry_id| {
                let key = format!("{}{}", schema::inbox_prefix(entry_id), schema::SEALED);
                let values = values(&area.document, &ROOT, &key);
                let entries = values.map(|(value, _)| WaitingEntry {
                    entry_id,
                    sealed: value
                        .as_bytes()
                        .and_then(|bytes| InboxCodec::decode_entry(entry_id, bytes)),
                });
                entries.collect::<Vec<_>>()
            })
            .collect()
    }

    /// Everything that waits for these files. Not what another device writes
    /// at the same time.
    pub fn remove(
        mut area: AreaDocument,
        entry_ids: impl IntoIterator<Item = InboxEntryId>,
    ) -> AreaDocument {
        for entry_id in entry_ids {
            let prefix = schema::inbox_prefix(entry_id);
            let sealed = (schema::SEALED.to_owned(), None);
            EntryFields::write(&mut area.document, &prefix, [sealed]);
        }
        area
    }
}

#[cfg(test)]
mod tests {
    use automerge::{AutoCommit, ReadDoc, ScalarValue, transaction::Transactable};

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

    fn remove(area: AreaDocument) -> AreaDocument {
        InboxDocumentMapper::remove(area, [ENTRY_ID])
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

    fn list(area: &AreaDocument) -> Vec<SealedEntry> {
        let entries = InboxDocumentMapper::list(area).into_iter();
        entries.map(|entry| entry.sealed.unwrap()).collect()
    }

    #[test]
    fn an_entry_waits_until_it_is_replaced_or_removed() {
        let mut other = sealed_entry(present("other"));
        other.entry_id = InboxEntryId::from_bytes([0x1f; 16]);
        let both = [sealed_entry(present("v1")), other.clone()];
        let area = InboxDocumentMapper::write(area(), &both);
        assert_eq!(list(&area), both);

        let area = write(area, ObjectState::Gone);
        assert_eq!(
            list(&area),
            [sealed_entry(ObjectState::Gone), other.clone()]
        );
        assert_eq!(list(&remove(area)), [other]);
    }

    /// Also the same version, fetched again because the entry was damaged.
    #[test]
    fn what_is_written_while_the_old_entry_is_removed_stays() {
        for version in ["v1", "v2"] {
            let old = || write(area(), present("v1"));
            let replace = |area| write(area, present(version));
            for area in [
                at_once(old(), remove, replace),
                at_once(old(), replace, remove),
            ] {
                assert_eq!(list(&area), [sealed_entry(present(version))]);
            }
        }
    }

    #[test]
    fn two_versions_written_at_the_same_time_both_wait() {
        let area = at_once(
            area(),
            |area| write(area, present("v1")),
            |area| write(area, ObjectState::Gone),
        );
        let entries = list(&area);
        assert_eq!(entries.len(), 2);
        for state in [present("v1"), ObjectState::Gone] {
            assert!(entries.contains(&sealed_entry(state)));
        }
        assert_eq!(list(&remove(area)), []);
    }

    #[test]
    fn what_is_damaged_or_newer_is_listed_as_unreadable() {
        let key = format!("{}{}", schema::inbox_prefix(ENTRY_ID), schema::SEALED);
        let mut cut = InboxCodec::encode_entry(&sealed_entry(present("v1")));
        cut.pop();
        for value in [ScalarValue::from(vec![9]), cut.into(), "newer".into()] {
            let mut area = area();
            area.document.put(ROOT, &key, value).unwrap();
            let unreadable = WaitingEntry {
                entry_id: ENTRY_ID,
                sealed: None,
            };
            assert_eq!(InboxDocumentMapper::list(&area), [unreadable]);
        }
        let mut stray = area();
        stray.document.put(ROOT, "inbox:nobody:sealed", 1).unwrap();
        assert_eq!(InboxDocumentMapper::list(&stray), []);
    }

    #[test]
    fn a_field_of_a_newer_app_stays() {
        let key = format!("{}newer", schema::inbox_prefix(ENTRY_ID));
        let mut area = write(area(), present("v1"));
        area.document.put(ROOT, &key, true).unwrap();
        let area = remove(area);
        assert_eq!(InboxDocumentMapper::list(&area), []);
        assert!(area.document.get(ROOT, &key).unwrap().is_some());
    }
}
