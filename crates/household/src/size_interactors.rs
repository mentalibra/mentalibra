//! What the page of the sizes can do.

use std::path::Path;

use mentalibra_core::{
    household::SizeId,
    size::{SizeDraft, SizeProblem},
    size_factory::SizeFactory,
    size_rules::SizeRules,
};
use mentalibra_store::{
    area_store::AreaStore, household_file_provider::HouseholdFileProvider, save_error::SaveError,
    secret_provider::SecretProvider,
};

use crate::{
    area_changes::AreaChanges,
    clock_provider::ClockProvider,
    dialog::{RemoveSizeOutcome, SaveSizeOutcome, SizeInput, SizesSummary},
    household_persons::HouseholdPersons,
    household_sizes::HouseholdSizes,
    session::Session,
    size_overview::SizeOverview,
    sync_notices::SyncNotices,
    sync_queue::SyncQueue,
};

/// Shows, saves and removes sizes.
#[derive(Debug)]
pub struct SizeInteractors {
    persons: HouseholdPersons,
    sizes: HouseholdSizes,
}

impl SizeInteractors {
    /// Works on the household in `folder` that is open in `session`.
    pub fn new(
        folder: &Path,
        session: Session,
        sync_queue: SyncQueue,
        notices: SyncNotices,
    ) -> Self {
        let areas = AreaStore::new(HouseholdFileProvider::new(folder));
        let area_changes = AreaChanges::new(session.clone(), areas, sync_queue, notices);
        Self {
            persons: HouseholdPersons::new(session.clone(), area_changes.clone()),
            sizes: HouseholdSizes::new(session, area_changes),
        }
    }

    /// # Panics
    /// If the household is locked.
    pub fn show_sizes(&self) -> SizesSummary {
        let persons = self.persons.list_names();
        SizesSummary {
            today: ClockProvider::read_local_time().today,
            sizes: SizeOverview::build(self.sizes.list(), &persons),
            persons,
        }
    }

    /// # Panics
    /// If the household is locked.
    pub fn save_size(&self, input: SizeInput) -> Result<SaveSizeOutcome, SaveError> {
        let persons = self.persons.list_names();
        let is_known = persons.iter().any(|it| it.person_id == input.person_id);
        let draft: Option<SizeDraft> = input.into();
        let Some(draft) = draft.filter(|_| is_known) else {
            return Ok(SaveSizeOutcome::Invalid(SizeProblem::PersonMissing));
        };
        let local_time = ClockProvider::read_local_time();
        if let Err(problem) = SizeRules::check(&draft, &local_time) {
            return Ok(SaveSizeOutcome::Invalid(problem));
        }
        let size_id = SecretProvider::draw_size_id();
        let size = SizeFactory::create(draft, size_id, &local_time);
        self.sizes.save(&size)?;
        Ok(SaveSizeOutcome::Saved)
    }

    pub fn remove_size(&self, size_id: &str) -> Result<RemoveSizeOutcome, SaveError> {
        let Some(size_id) = SizeId::parse(size_id) else {
            return Ok(RemoveSizeOutcome::Missing);
        };
        Ok(if self.sizes.remove(size_id)? {
            RemoveSizeOutcome::Saved
        } else {
            RemoveSizeOutcome::Missing
        })
    }
}

#[cfg(test)]
mod tests {
    use jiff::ToSpan;
    use mentalibra_core::size::SizeKind;

    use super::*;
    use crate::setup_interactors::test_data::*;

    /// A founded household, open in the session.
    fn founded() -> (TestDevice, SizeInteractors) {
        let device = TestDevice::new();
        let session = Session::default();
        device
            .launch_app(&session)
            .create_household(&draft(), PIN)
            .unwrap();
        let interactors = SizeInteractors::new(
            device.folder.path(),
            session,
            unheard_queue(),
            SyncNotices::default(),
        );
        (device, interactors)
    }

    fn input(shown: &SizesSummary) -> SizeInput {
        SizeInput {
            person_id: shown.persons[0].person_id.clone(),
            kind: SizeKind::Other(" Helmet ".to_owned()),
            value: " 52 ".to_owned(),
            measured_on: shown.today,
        }
    }

    #[test]
    fn a_size_is_shown_until_it_is_removed() {
        let (_device, interactors) = founded();
        let shown = interactors.show_sizes();
        assert_eq!(shown.sizes, []);
        let saved = interactors.save_size(input(&shown)).unwrap();
        assert_eq!(saved, SaveSizeOutcome::Saved);
        let shown = interactors.show_sizes();
        let row = &shown.sizes[0].rows[0];
        assert_eq!(row.kind, SizeKind::Other("Helmet".to_owned()));
        assert_eq!((row.value.as_str(), row.is_latest), ("52", true));
        assert_eq!(row.measured_on, shown.today);
        let remove = || interactors.remove_size(&row.size_id).unwrap();
        assert_eq!(remove(), RemoveSizeOutcome::Saved);
        assert_eq!(interactors.show_sizes().sizes, []);
        assert_eq!(remove(), RemoveSizeOutcome::Missing);
        let odd = interactors.remove_size("odd").unwrap();
        assert_eq!(odd, RemoveSizeOutcome::Missing);
    }

    #[test]
    fn what_cannot_be_is_not_saved() {
        let (_device, interactors) = founded();
        let shown = interactors.show_sizes();
        let tomorrow = shown.today.checked_add(1.day()).unwrap();
        let odd = [
            (
                SizeInput {
                    measured_on: tomorrow,
                    ..input(&shown)
                },
                SizeProblem::DateInFuture,
            ),
            (
                SizeInput {
                    person_id: "odd".to_owned(),
                    ..input(&shown)
                },
                SizeProblem::PersonMissing,
            ),
            (
                SizeInput {
                    person_id: "f".repeat(32),
                    ..input(&shown)
                },
                SizeProblem::PersonMissing,
            ),
        ];
        for (input, problem) in odd {
            let outcome = interactors.save_size(input).unwrap();
            assert_eq!(outcome, SaveSizeOutcome::Invalid(problem));
        }
        assert_eq!(interactors.show_sizes().sizes, []);
    }
}
