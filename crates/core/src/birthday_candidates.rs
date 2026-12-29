//! Whose birthday can be added.

use std::collections::BTreeSet;

use crate::{
    birthday::BirthdayCandidate, event_draft::EventEntry, event_identifiers::EventIdentifiers,
    household::EventId, person::CaredForPerson,
};

/// Finds birthdays the household knows already.
#[derive(Debug)]
pub struct BirthdayCandidates;

impl BirthdayCandidates {
    /// Everybody with a known date, in the order of `persons`.
    pub fn list(persons: Vec<CaredForPerson>, events: &[EventEntry]) -> Vec<BirthdayCandidate> {
        let current = events.iter().map(|entry| &entry.event);
        let current = current.filter(|event| event.trashed_at.is_none());
        let known: BTreeSet<EventId> = current.map(|event| event.event_id).collect();
        let candidates = persons.into_iter().filter_map(|person| {
            Some(BirthdayCandidate {
                person_id: person.person_id,
                name: person.name,
                birth_date: person.birth_date?,
                is_added: known.contains(&EventIdentifiers::from_person(person.person_id)),
            })
        });
        candidates.collect()
    }
}

#[cfg(test)]
mod tests {
    use jiff::civil::date;

    use super::*;
    use crate::{
        birthday::BirthdayDraft,
        birthday_document_mapper::BirthdayDocumentMapper,
        birthday_factory::{BirthdayFactory, test_data::*},
        event_document_mapper::EventDocumentMapper,
        household::{MemberId, Timestamp},
        household_document_mapper::test_data::founding_documents,
        visibility::Visibility,
    };

    #[test]
    fn whoever_is_in_the_calendar_is_marked() {
        let person = |number, name: &str, birth_date| CaredForPerson {
            person_id: MemberId::from_bytes([number; 16]),
            name: name.into(),
            birth_date,
        };
        let day = date(2019, 3, 1);
        let persons = vec![
            person(1, "Mia", Some(day)),
            person(2, "Jonas", None),
            person(3, "Kim", Some(day)),
        ];
        let draft = BirthdayDraft {
            person_id: Some(persons[0].person_id),
            ..draft(1, 3, Some(2019))
        };
        let birthday = BirthdayFactory::create(draft, EventId::from_bytes([9; 16]), &on(TODAY));
        let family = founding_documents().remove(0);
        let family = BirthdayDocumentMapper::write(family, &birthday);
        let mut events = EventDocumentMapper::list(&family, Visibility::Shared);
        let list = |events: &[EventEntry]| {
            let candidates = BirthdayCandidates::list(persons.clone(), events).into_iter();
            let candidates = candidates.map(|one| (one.name, one.birth_date, one.is_added));
            candidates.collect::<Vec<_>>()
        };
        let expected = |is_added| [("Mia".into(), day, is_added), ("Kim".into(), day, false)];
        assert_eq!(list(&events), expected(true));
        events[0].event.trashed_at = Some(Timestamp { unix_millis: 9 });
        assert_eq!(list(&events), expected(false));
    }
}
