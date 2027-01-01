//! What happens with the routines of the household day by day.

use jiff::{ToSpan, civil::Date};
use mentalibra_core::{
    household::AreaDocument,
    routine::Routine,
    routine_document_mapper::RoutineDocumentMapper,
    routine_entries::RoutineEntries,
    routine_rules::RoutineRules,
    run::{RoutineRun, RunKey},
    run_document_mapper::RunDocumentMapper,
    run_plan_factory::RunPlanFactory,
};
use mentalibra_store::save_error::SaveError;
use serde::Serialize;

use crate::{area_changes::AreaChanges, session::Session};

/// So far back, evenings still say something about the next ones.
const RECENT_DAYS: i32 = 56;

/// How changing a run ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum ChangeRunOutcome {
    Saved,
    /// The routine is gone, or its plan does not know the step.
    Missing,
}

/// Keeps runs in the family area. Nothing can change them between finding and
/// saving, not even a sync.
#[derive(Debug, Clone)]
pub struct HouseholdRuns {
    session: Session,
    area_changes: AreaChanges,
}

impl HouseholdRuns {
    pub const fn new(session: Session, area_changes: AreaChanges) -> Self {
        Self {
            session,
            area_changes,
        }
    }

    /// Without anything tapped if nobody has begun. `None` if the routine is
    /// gone.
    ///
    /// # Panics
    /// If the household is locked.
    pub fn find(&self, key: RunKey) -> Option<(Routine, RoutineRun)> {
        let family = self.session.read_open_household().into_family_area();
        find_in(&family.document, key)
    }

    /// The runs of the last eight weeks that somebody began. It looks at one
    /// day after the other, however many days another device made up.
    ///
    /// # Panics
    /// If the household is locked.
    pub fn list_recent(&self, routines: &[Routine], today: Date) -> Vec<RoutineRun> {
        let family = self.session.read_open_household().into_family_area();
        let family = &family.document;
        // Somewhere else it may already be tomorrow.
        let days = (-1..=RECENT_DAYS).filter_map(|ago| today.checked_sub(ago.days()).ok());
        let days: Vec<_> = days.collect();
        let runs = routines.iter().flat_map(|routine| {
            let days = days.iter();
            days.filter_map(move |day| Self::read(family, routine, *day))
        });
        runs.filter(|run| !run.begun.is_empty()).collect()
    }

    /// `None` if the time zone of the routine is unknown.
    pub fn read(family: &AreaDocument, routine: &Routine, day: Date) -> Option<RoutineRun> {
        let key = RunKey {
            routine_id: routine.routine_id,
            day,
        };
        let usual = RunPlanFactory::create(routine, day).ok()?;
        Some(RunDocumentMapper::read(family, key, usual))
    }

    /// Saves what `change` makes of a run. With `None` it stays as it is.
    pub fn change(
        &self,
        key: RunKey,
        change: impl FnOnce(RoutineRun) -> Option<RoutineRun>,
    ) -> Result<ChangeRunOutcome, SaveError> {
        let is_saved = self.area_changes.save_and_commit(|open| {
            let mut family = open.into_family_area();
            let (_, run) = find_in(&family.document, key)?;
            family.document = RunDocumentMapper::write(family.document, &change(run)?);
            Some(family)
        })?;
        Ok(if is_saved {
            ChangeRunOutcome::Saved
        } else {
            ChangeRunOutcome::Missing
        })
    }
}

fn find_in(family: &AreaDocument, key: RunKey) -> Option<(Routine, RoutineRun)> {
    let routines = RoutineDocumentMapper::list(family);
    let routine = RoutineEntries::find(routines, key.routine_id)?;
    let is_usable = routine.trashed_at.is_none() && RoutineRules::is_readable(&routine);
    let run = HouseholdRuns::read(family, &routine, key.day).filter(|_| is_usable)?;
    Some((routine, run))
}
