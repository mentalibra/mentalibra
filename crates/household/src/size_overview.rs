//! Which sizes the page shows.

use std::{cmp::Reverse, collections::BTreeSet};

use mentalibra_core::{
    household::MemberId,
    size::{SizeEntry, SizeKind},
    size_entries::SizeEntries,
};

use crate::dialog::{PersonName, PersonSizes, QuestionInput, SizeRow, TaskRow};

/// Sorts sizes the way somebody in a shop looks for them.
#[derive(Debug)]
pub struct SizeOverview;

impl SizeOverview {
    /// Everybody with a size, in the order of the persons. The latest size of
    /// each kind comes first.
    pub fn build(mut sizes: Vec<SizeEntry>, persons: &[PersonName]) -> Vec<PersonSizes> {
        sizes.sort_by_key(|size| Reverse((size.measured_on, size.created_at, size.size_id)));
        // Stays in this order within a kind.
        sizes.sort_by(|one, other| one.kind.cmp(&other.kind));
        let persons = persons.iter().map(|person| PersonSizes {
            person_id: person.person_id.clone(),
            name: person.name.clone(),
            rows: list_rows(&sizes, &person.person_id),
        });
        persons.filter(|person| !person.rows.is_empty()).collect()
    }

    /// Says beside each question for a size which one is known by now.
    pub fn name_latest<'a>(rows: impl Iterator<Item = &'a mut TaskRow>, sizes: &[SizeEntry]) {
        for row in rows {
            let Some(QuestionInput::Size {
                person_id, size, ..
            }) = &row.draft.question
            else {
                continue;
            };
            let person_id = MemberId::parse(person_id);
            let latest = person_id.and_then(|id| SizeEntries::find_latest(sizes, id, size));
            row.latest_size = latest.map(|size| size.value.clone());
        }
    }
}

fn list_rows(sizes: &[SizeEntry], person_id: &str) -> Vec<SizeRow> {
    let mut seen: BTreeSet<&SizeKind> = BTreeSet::new();
    let own = sizes.iter();
    let own = own.filter(|size| size.person_id.to_string() == person_id);
    own.map(|size| SizeRow {
        size_id: size.size_id.to_string(),
        kind: size.kind.clone(),
        value: size.value.clone(),
        measured_on: size.measured_on,
        is_from_answer: size.is_from_answer,
        is_latest: seen.insert(&size.kind),
    })
    .collect()
}

#[cfg(test)]
mod tests {
    use jiff::civil::date;
    use mentalibra_core::household::{SizeId, Timestamp};

    use super::*;

    const MIA: MemberId = MemberId::from_bytes([1; 16]);
    const SAM: MemberId = MemberId::from_bytes([2; 16]);

    fn person(person_id: MemberId, name: &str) -> PersonName {
        PersonName {
            person_id: person_id.to_string(),
            name: name.to_owned(),
            is_member: false,
            is_me: false,
        }
    }

    /// Created in the order of their numbers.
    fn size(number: u8, kind: SizeKind, value: &str, month: i8) -> SizeEntry {
        SizeEntry {
            is_from_answer: false,
            size_id: SizeId::from_bytes([9 - number; 16]),
            person_id: MIA,
            kind,
            value: value.to_owned(),
            measured_on: date(2026, month, 1),
            created_at: Timestamp {
                unix_millis: number.into(),
            },
        }
    }

    #[test]
    fn the_latest_size_of_each_kind_comes_first() {
        let helmet = SizeKind::Other("Helmet".to_owned());
        let sizes = vec![
            size(1, SizeKind::Clothes, "122", 4),
            size(2, SizeKind::Shoes, "30", 3),
            size(3, helmet, "52", 1),
            size(4, SizeKind::Shoes, "31", 9),
            // Of the same day, the one typed later.
            size(5, SizeKind::Shoes, "32", 9),
            size(6, SizeKind::Shoes, "29", 1),
        ];
        let persons = [person(SAM, "Sam"), person(MIA, "Mia")];
        let shown = SizeOverview::build(sizes, &persons);
        assert_eq!(shown.len(), 1);
        assert_eq!(shown[0].name, "Mia");
        assert_eq!(shown[0].person_id, MIA.to_string());
        let rows = shown[0].rows.iter();
        let rows: Vec<_> = rows
            .map(|row| (row.value.as_str(), row.is_latest))
            .collect();
        let expected = [
            ("32", true),
            ("31", false),
            ("30", false),
            ("29", false),
            ("122", true),
            ("52", true),
        ];
        assert_eq!(rows, expected);
    }
}
