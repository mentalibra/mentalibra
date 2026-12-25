//! What the pages show about a cared-for person.

use mentalibra_core::person::CaredForPerson;

use crate::dialog::CaredForPersonSummary;

impl From<&CaredForPerson> for CaredForPersonSummary {
    fn from(person: &CaredForPerson) -> Self {
        Self {
            person_id: person.person_id.to_string(),
            name: person.name.clone(),
            birth_date: person.birth_date,
        }
    }
}
