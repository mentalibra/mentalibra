//! Changing a cared-for person.

use crate::person::{CaredForPerson, CaredForPersonDraft};

/// Brings a checked draft into an existing person.
#[derive(Debug)]
pub struct PersonUpdate;

impl PersonUpdate {
    /// The same person with the new name and birth date.
    pub fn apply(person: CaredForPerson, draft: CaredForPersonDraft) -> CaredForPerson {
        CaredForPerson {
            name: draft.name,
            birth_date: draft.birth_date,
            ..person
        }
    }
}

#[cfg(test)]
mod tests {
    use jiff::civil::date;

    use super::*;
    use crate::household::MemberId;

    #[test]
    fn a_changed_person_stays_the_same_one() {
        let person = CaredForPerson {
            person_id: MemberId::from_bytes([7; 16]),
            name: "Mai".into(),
            birth_date: Some(date(2019, 5, 4)),
        };
        let draft = CaredForPersonDraft {
            name: "Mia".into(),
            birth_date: None,
        };
        assert_eq!(
            PersonUpdate::apply(person.clone(), draft),
            CaredForPerson {
                name: "Mia".into(),
                birth_date: None,
                ..person
            }
        );
    }
}
