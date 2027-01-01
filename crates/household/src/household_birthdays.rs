//! The birthdays in the calendar of the household.

use mentalibra_core::{
    birthday::{Birthday, BirthdayCandidate},
    birthday_candidates::BirthdayCandidates,
    birthday_document_mapper::BirthdayDocumentMapper,
    event_document_mapper::EventDocumentMapper,
    person_document_mapper::PersonDocumentMapper,
    visibility::Visibility,
};
use mentalibra_store::save_error::SaveError;

use crate::{area_changes::AreaChanges, session::Session};

/// Keeps birthdays in the family area, as events of everybody.
#[derive(Debug, Clone)]
pub struct HouseholdBirthdays {
    session: Session,
    area_changes: AreaChanges,
}

impl HouseholdBirthdays {
    pub const fn new(session: Session, area_changes: AreaChanges) -> Self {
        Self {
            session,
            area_changes,
        }
    }

    /// Everybody whose birthday the household knows.
    ///
    /// # Panics
    /// If the household is locked.
    pub fn list_candidates(&self) -> Vec<BirthdayCandidate> {
        let family = self.session.read_open_household().into_family_area();
        let persons = PersonDocumentMapper::list_cared_for_persons(&family.document);
        let events = EventDocumentMapper::list(&family.document, Visibility::Shared);
        BirthdayCandidates::list(persons, &events)
    }

    /// All of them at once.
    pub fn save(&self, birthdays: &[Birthday]) -> Result<(), SaveError> {
        self.area_changes.save_new(
            |open| {
                let mut family = open.into_family_area();
                let birthdays = birthdays.iter();
                family.document = birthdays.fold(family.document, BirthdayDocumentMapper::write);
                Some(family)
            },
            |saved| {
                let mut birthdays = birthdays.iter();
                birthdays.all(|birthday| BirthdayDocumentMapper::contains(saved, birthday))
            },
        )?;
        Ok(())
    }
}
