//! Creating a cared-for person.

use crate::{
    household::MemberId,
    person::{CaredForPerson, CaredForPersonDraft},
};

/// Creates a cared-for person from a checked draft.
#[derive(Debug)]
pub struct PersonFactory;

impl PersonFactory {
    pub fn create(draft: CaredForPersonDraft, person_id: MemberId) -> CaredForPerson {
        CaredForPerson {
            person_id,
            name: draft.name,
            birth_date: draft.birth_date,
        }
    }
}

#[cfg(test)]
mod tests {
    use jiff::civil::date;

    use super::*;

    #[test]
    fn a_new_person_has_what_was_typed() {
        let birth_date = Some(date(2019, 5, 4));
        let draft = CaredForPersonDraft {
            name: "Mia".into(),
            birth_date,
        };
        let person_id = MemberId::from_bytes([7; 16]);
        assert_eq!(
            PersonFactory::create(draft, person_id),
            CaredForPerson {
                person_id,
                name: "Mia".into(),
                birth_date,
            }
        );
    }
}
