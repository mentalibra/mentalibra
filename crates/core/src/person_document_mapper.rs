//! Translates between cared-for persons and the family document.

use automerge::{AutoCommit, ObjId, ROOT, ReadDoc, transaction::Transactable};
use jiff::civil::Date;

use crate::{
    area_schema as schema,
    document_fields::{child, map_in, put, text},
    household::{AreaDocument, MemberId},
    person::CaredForPerson,
};

/// Writes and reads cared-for persons. Each has an entry of its own at the
/// root: in a common collection, two devices adding the first person at once
/// would lose one of them.
#[derive(Debug)]
pub struct PersonDocumentMapper;

impl PersonDocumentMapper {
    /// Writes only what differs, so that a change made elsewhere at the same
    /// time is kept. That also leaves a value alone that this app cannot read,
    /// unless it gets a new one.
    pub fn write(mut area: AreaDocument, person: &CaredForPerson) -> AreaDocument {
        let document = &mut area.document;
        let entry = map_in(document, &ROOT, &field_of(person.person_id));
        if text(document, &entry, schema::NAME).as_ref() != Some(&person.name) {
            put(document, &entry, schema::NAME, person.name.as_str());
        }
        if birth_date_in(document, &entry) != person.birth_date {
            match person.birth_date {
                Some(date) => put(document, &entry, schema::BIRTH_DATE, date.to_string()),
                None => document
                    .delete(&entry, schema::BIRTH_DATE)
                    .expect("the value was just read"),
            }
        }
        area
    }

    /// `None` if the person is missing or has no readable name.
    pub fn find(area: &AreaDocument, person_id: MemberId) -> Option<CaredForPerson> {
        let document = &area.document;
        let entry = child(document, &ROOT, &field_of(person_id))?;
        Some(CaredForPerson {
            person_id,
            name: text(document, &entry, schema::NAME)?,
            birth_date: birth_date_in(document, &entry),
        })
    }

    /// Everybody with a readable name, ordered by identifier.
    pub fn list_cared_for_persons(area: &AreaDocument) -> Vec<CaredForPerson> {
        area.document
            .keys(ROOT)
            .filter_map(|field| MemberId::parse(field.strip_prefix(schema::PERSON)?))
            .filter_map(|person_id| Self::find(area, person_id))
            .collect()
    }
}

fn field_of(person_id: MemberId) -> String {
    format!("{}{person_id}", schema::PERSON)
}

fn birth_date_in(document: &AutoCommit, entry: &ObjId) -> Option<Date> {
    text(document, entry, schema::BIRTH_DATE)?.parse().ok()
}

#[cfg(test)]
mod tests {
    use jiff::civil::date;

    use super::*;
    use crate::household_document_mapper::{HouseholdDocumentMapper, test_data::*};

    type Mapper = PersonDocumentMapper;

    fn family() -> AreaDocument {
        founding_documents().remove(0)
    }

    fn fork(area: &mut AreaDocument) -> AreaDocument {
        AreaDocument {
            area_id: area.area_id,
            document: area.document.fork(),
        }
    }

    fn person(number: u8, name: &str, birth_date: Option<Date>) -> CaredForPerson {
        CaredForPerson {
            person_id: MemberId::from_bytes([number; 16]),
            name: name.into(),
            birth_date,
        }
    }

    /// Merges in both directions, which must come to the same.
    fn persons_after_merge(mut one: AreaDocument, mut other: AreaDocument) -> Vec<CaredForPerson> {
        let mut turned = fork(&mut other);
        turned.document.merge(&mut one.document).unwrap();
        one.document.merge(&mut other.document).unwrap();
        let persons = Mapper::list_cared_for_persons(&one);
        assert_eq!(Mapper::list_cared_for_persons(&turned), persons);
        persons
    }

    #[test]
    fn persons_are_read_as_they_were_written() {
        let mia = person(1, "Mia", Some(date(2019, 5, 4)));
        let jonas = person(2, "Jonas", None);
        assert_eq!(Mapper::list_cared_for_persons(&family()), []);
        let area = Mapper::write(Mapper::write(family(), &jonas), &mia);
        assert_eq!(Mapper::find(&area, mia.person_id), Some(mia.clone()));
        assert_eq!(Mapper::find(&area, MemberId::from_bytes([3; 16])), None);
        assert_eq!(Mapper::list_cared_for_persons(&area), [mia, jonas]);
        // The rest of the household is untouched.
        let before = HouseholdDocumentMapper::read_household(&[family()]);
        assert_eq!(HouseholdDocumentMapper::read_household(&[area]), before);
    }

    #[test]
    fn a_birth_date_can_be_changed_and_taken_away() {
        let mut area = family();
        for birth_date in [Some(date(2019, 5, 4)), Some(date(2019, 4, 5)), None] {
            let mia = person(1, "Mia", birth_date);
            area = Mapper::write(area, &mia);
            assert_eq!(Mapper::list_cared_for_persons(&area), [mia]);
        }
    }

    #[test]
    fn first_persons_added_on_two_devices_are_both_kept() {
        let mut area = family();
        let (mia, jonas) = (person(1, "Mia", None), person(2, "Jonas", None));
        let other = Mapper::write(fork(&mut area), &jonas);
        let area = Mapper::write(area, &mia);
        assert_eq!(persons_after_merge(area, other), [mia, jonas]);
    }

    #[test]
    fn name_and_birth_date_changed_on_two_devices_are_both_kept() {
        let (before, after) = (date(2019, 5, 4), date(2019, 4, 5));
        let mut area = Mapper::write(family(), &person(1, "Mai", Some(before)));
        let other = Mapper::write(fork(&mut area), &person(1, "Mai", Some(after)));
        let area = Mapper::write(area, &person(1, "Mia", Some(before)));
        let expected = person(1, "Mia", Some(after));
        assert_eq!(persons_after_merge(area, other), [expected]);
    }

    #[test]
    fn writing_the_same_again_changes_nothing() {
        let mia = person(1, "Mia", Some(date(2019, 5, 4)));
        let mut area = Mapper::write(family(), &mia);
        let before = area.document.get_heads();
        let mut area = Mapper::write(area, &mia);
        assert_eq!(area.document.get_heads(), before);
    }

    #[test]
    fn broken_entries_of_another_device_do_not_hide_the_others() {
        let mia = person(1, "Mia", None);
        let mut area = Mapper::write(family(), &mia);
        let document = &mut area.document;
        put(document, &ROOT, "person:no id", "text");
        put(document, &ROOT, &field_of(MemberId::from_bytes([2; 16])), 1);
        map_in(document, &ROOT, &field_of(MemberId::from_bytes([3; 16])));
        let undated = map_in(document, &ROOT, &field_of(mia.person_id));
        put(document, &undated, schema::BIRTH_DATE, "4 May");
        assert_eq!(Mapper::list_cared_for_persons(&area), [mia]);
    }

    #[test]
    fn an_unreadable_birth_date_stays_until_it_gets_a_new_one() {
        let mut mia = person(1, "Mai", None);
        let mut area = Mapper::write(family(), &mia);
        let entry = map_in(&mut area.document, &ROOT, &field_of(mia.person_id));
        put(&mut area.document, &entry, schema::BIRTH_DATE, "4 May");
        let stored = |area: &AreaDocument| text(&area.document, &entry, schema::BIRTH_DATE);

        mia.name = "Mia".into();
        let area = Mapper::write(area, &mia);
        assert_eq!(stored(&area).as_deref(), Some("4 May"));
        mia.birth_date = Some(date(2019, 5, 4));
        let area = Mapper::write(area, &mia);
        assert_eq!(stored(&area).as_deref(), Some("2019-05-04"));
    }
}
