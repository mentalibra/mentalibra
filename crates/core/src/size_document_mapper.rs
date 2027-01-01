//! Translates between sizes and the family document.

use automerge::{AutoCommit, ObjId, ROOT, ReadDoc};

use crate::{
    area_schema as schema,
    document_fields::{child, delete, new_map, number, put, text},
    household::{AreaDocument, MemberId, SizeId, Timestamp},
    size::{SizeEntry, SizeKind},
};

const SHOES: &str = "shoes";
const CLOTHES: &str = "clothes";
const OTHER: &str = "other";

/// Writes, reads and removes sizes. Each has an entry of its own at the root,
/// for the same reason as in `PersonDocumentMapper`.
#[derive(Debug)]
pub struct SizeDocumentMapper;

impl SizeDocumentMapper {
    /// Adds a new size.
    pub fn write(mut area: AreaDocument, size: &SizeEntry) -> AreaDocument {
        let document = &mut area.document;
        let entry = new_map(document, &ROOT, &schema::size_key(size.size_id));
        let kind = match &size.kind {
            SizeKind::Shoes => SHOES,
            SizeKind::Clothes => CLOTHES,
            SizeKind::Other(label) => {
                put(document, &entry, schema::LABEL, label.as_str());
                OTHER
            }
        };
        put(document, &entry, schema::KIND, kind);
        let person_id = size.person_id.to_string();
        put(document, &entry, schema::MEMBER_ID, person_id);
        put(document, &entry, schema::VALUE, size.value.as_str());
        put(document, &entry, schema::ON, size.measured_on.to_string());
        let created_at = size.created_at.unix_millis;
        put(document, &entry, schema::CREATED_AT, created_at);
        area
    }

    /// Every size that can be read, ordered by identifier.
    pub fn list(area: &AreaDocument) -> Vec<SizeEntry> {
        let document = &area.document;
        let sizes = document.keys(ROOT).filter_map(|field| {
            let size_id = SizeId::parse(field.strip_prefix(schema::SIZE)?)?;
            size_in(document, &child(document, &ROOT, &field)?, size_id)
        });
        sizes.collect()
    }

    /// `None` if there is no such size.
    pub fn remove(mut area: AreaDocument, size_id: SizeId) -> Option<AreaDocument> {
        let field = schema::size_key(size_id);
        child(&area.document, &ROOT, &field)?;
        delete(&mut area.document, &ROOT, &field);
        Some(area)
    }
}

fn size_in(document: &AutoCommit, entry: &ObjId, size_id: SizeId) -> Option<SizeEntry> {
    let kind = match text(document, entry, schema::KIND)?.as_str() {
        SHOES => SizeKind::Shoes,
        CLOTHES => SizeKind::Clothes,
        OTHER => SizeKind::Other(text(document, entry, schema::LABEL)?),
        _ => return None,
    };
    let unix_millis = number(document, entry, schema::CREATED_AT)?;
    Some(SizeEntry {
        size_id,
        person_id: MemberId::parse(&text(document, entry, schema::MEMBER_ID)?)?,
        kind,
        value: text(document, entry, schema::VALUE)?,
        measured_on: text(document, entry, schema::ON)?.parse().ok()?,
        created_at: Timestamp { unix_millis },
        is_from_answer: false,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        document_fields::map_in, household_document_mapper::test_data::founding_documents,
        size::test_data::entry,
    };

    type Mapper = SizeDocumentMapper;

    fn family() -> AreaDocument {
        founding_documents().remove(0)
    }

    #[test]
    fn sizes_are_read_as_they_were_written() {
        let kinds = [
            SizeKind::Shoes,
            SizeKind::Clothes,
            SizeKind::Other("Helmet".into()),
        ];
        let sizes: Vec<_> = (1..)
            .zip(kinds)
            .map(|(number, kind)| SizeEntry {
                kind,
                ..entry(number)
            })
            .collect();
        let area = sizes.iter().fold(family(), Mapper::write);
        assert_eq!(Mapper::list(&area), sizes);
    }

    #[test]
    fn a_removed_size_is_gone() {
        let area = Mapper::write(Mapper::write(family(), &entry(1)), &entry(2));
        let area = Mapper::remove(area, entry(1).size_id).unwrap();
        assert_eq!(Mapper::list(&area), [entry(2)]);
        assert!(Mapper::remove(area, entry(1).size_id).is_none());
    }

    #[test]
    fn first_sizes_added_on_two_devices_are_both_kept() {
        let mut area = family();
        let other = AreaDocument {
            area_id: area.area_id,
            document: area.document.fork(),
        };
        let mut other = Mapper::write(other, &entry(2));
        let mut area = Mapper::write(area, &entry(1));
        area.document.merge(&mut other.document).unwrap();
        assert_eq!(Mapper::list(&area), [entry(1), entry(2)]);
    }

    #[test]
    fn broken_entries_of_another_device_do_not_hide_the_others() {
        let mut area = Mapper::write(family(), &entry(1));
        let document = &mut area.document;
        put(document, &ROOT, "size:no id", "text");
        put(document, &ROOT, &schema::size_key(entry(2).size_id), 1);
        let helmet = SizeEntry {
            kind: SizeKind::Other("Helmet".into()),
            ..entry(3)
        };
        for (key, value) in [
            (schema::KIND, "wings"),
            (schema::LABEL, ""),
            (schema::MEMBER_ID, "nobody"),
            (schema::ON, "today"),
        ] {
            let mut broken = Mapper::write(
                AreaDocument {
                    area_id: area.area_id,
                    document: area.document.fork(),
                },
                &helmet,
            );
            let document = &mut broken.document;
            let entry_3 = map_in(document, &ROOT, &schema::size_key(helmet.size_id));
            if value.is_empty() {
                delete(document, &entry_3, key);
            } else {
                put(document, &entry_3, key, value);
            }
            assert_eq!(Mapper::list(&broken), [entry(1)], "{key}");
        }
    }
}
