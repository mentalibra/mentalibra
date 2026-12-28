//! The routines of the household.

use mentalibra_core::{
    household::RoutineId, routine::Routine, routine_document_mapper::RoutineDocumentMapper,
    routine_draft::RoutineProblem, routine_entries::RoutineEntries,
};
use mentalibra_store::save_error::SaveError;
use serde::Serialize;

use crate::{area_changes::AreaChanges, session::Session};

/// How changing a routine ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", content = "value")]
pub enum ChangeRoutineOutcome {
    Saved,
    Invalid(RoutineProblem),
    Missing,
    /// It is no longer as the form showed it.
    Outdated,
}

/// Keeps routines in the family area, where every member sees and changes
/// them. Nothing can change them between finding and saving, not even a sync.
#[derive(Debug, Clone)]
pub struct HouseholdRoutines {
    session: Session,
    area_changes: AreaChanges,
}

impl HouseholdRoutines {
    pub const fn new(session: Session, area_changes: AreaChanges) -> Self {
        Self {
            session,
            area_changes,
        }
    }

    /// Also those in the trash.
    ///
    /// # Panics
    /// If the household is locked.
    pub fn list(&self) -> Vec<Routine> {
        let family = self.session.read_open_household().into_family_area();
        RoutineDocumentMapper::list(&family.document)
    }

    /// Saves a new routine.
    pub fn save(&self, routine: &Routine) -> Result<(), SaveError> {
        self.area_changes.save_new(
            |open| {
                let mut family = open.into_family_area();
                family.document = RoutineDocumentMapper::write(family.document, routine);
                Some(family)
            },
            |saved| {
                let saved = RoutineDocumentMapper::list(saved);
                RoutineEntries::find(saved, routine.routine_id).is_some()
            },
        )?;
        Ok(())
    }

    /// Saves what `change` makes of a routine, also of one in the trash. With
    /// `None` it is out of date and stays as it is.
    pub fn change(
        &self,
        routine_id: RoutineId,
        change: impl FnOnce(Routine) -> Option<Routine>,
    ) -> Result<ChangeRoutineOutcome, SaveError> {
        let mut refused = ChangeRoutineOutcome::Missing;
        let is_saved = self.area_changes.save_and_commit(|open| {
            let mut family = open.into_family_area();
            let routines = RoutineDocumentMapper::list(&family.document);
            let routine = RoutineEntries::find(routines, routine_id)?;
            refused = ChangeRoutineOutcome::Outdated;
            family.document = RoutineDocumentMapper::write(family.document, &change(routine)?);
            Some(family)
        })?;
        Ok(if is_saved {
            ChangeRoutineOutcome::Saved
        } else {
            refused
        })
    }
}
