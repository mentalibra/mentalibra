//! What the page of a run can do.

use std::path::Path;

use mentalibra_core::{
    household::{RoutineId, StepId},
    run,
    run_rules::RunRules,
    run_schedule::RunSchedule,
    run_update::RunUpdate,
};
use mentalibra_store::{
    area_store::AreaStore, household_file_provider::HouseholdFileProvider, save_error::SaveError,
};

use crate::{
    area_changes::AreaChanges,
    clock_provider::ClockProvider,
    dialog::{RunKey, RunSummary},
    household_runs::{ChangeRunOutcome, HouseholdRuns},
    session::Session,
    sync_notices::SyncNotices,
    sync_queue::SyncQueue,
};

/// Accompanies a routine on one day.
#[derive(Debug)]
pub struct RunInteractors {
    runs: HouseholdRuns,
}

impl RunInteractors {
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
            runs: HouseholdRuns::new(session, area_changes),
        }
    }

    /// `None` if the routine is gone.
    ///
    /// # Panics
    /// If the household is locked.
    pub fn show_run(&self, key: &RunKey) -> Option<RunSummary> {
        let local_time = ClockProvider::read_local_time();
        let (routine, run) = self.runs.find(to_run_key(key)?)?;
        let progress = RunSchedule::build(&run, local_time.now);
        Some((&routine, key.day, progress, &local_time).into())
    }

    pub fn start_step(&self, key: &RunKey, step_id: &str) -> Result<ChangeRunOutcome, SaveError> {
        let now = ClockProvider::read_clock();
        match (to_run_key(key), StepId::parse(step_id)) {
            (Some(key), Some(step_id)) => self
                .runs
                .change(key, |run| RunUpdate::start_step(run, step_id, now)),
            _ => Ok(ChangeRunOutcome::Missing),
        }
    }

    pub fn undo_step(&self, key: &RunKey, step_id: &str) -> Result<ChangeRunOutcome, SaveError> {
        match (to_run_key(key), StepId::parse(step_id)) {
            (Some(key), Some(step_id)) => self
                .runs
                .change(key, |run| Some(RunUpdate::undo_step(run, step_id))),
            _ => Ok(ChangeRunOutcome::Missing),
        }
    }

    /// `minutes` are all additional ones together.
    pub fn extend_step(
        &self,
        key: &RunKey,
        step_id: &str,
        minutes: u16,
    ) -> Result<ChangeRunOutcome, SaveError> {
        let step_id = StepId::parse(step_id).filter(|_| RunRules::is_possible_extension(minutes));
        match (to_run_key(key), step_id) {
            (Some(key), Some(step_id)) => self
                .runs
                .change(key, |run| RunUpdate::extend_step(run, step_id, minutes)),
            _ => Ok(ChangeRunOutcome::Missing),
        }
    }

    pub fn finish_run(&self, key: &RunKey) -> Result<ChangeRunOutcome, SaveError> {
        let now = ClockProvider::read_clock();
        match to_run_key(key) {
            Some(key) => self.runs.change(key, |run| RunUpdate::finish(run, now)),
            None => Ok(ChangeRunOutcome::Missing),
        }
    }

    pub fn skip_run(&self, key: &RunKey) -> Result<ChangeRunOutcome, SaveError> {
        match to_run_key(key) {
            Some(key) => self.runs.change(key, |run| Some(RunUpdate::skip(run))),
            None => Ok(ChangeRunOutcome::Missing),
        }
    }
}

fn to_run_key(key: &RunKey) -> Option<run::RunKey> {
    Some(run::RunKey {
        routine_id: RoutineId::parse(&key.routine_id)?,
        day: key.day,
    })
}

#[cfg(test)]
mod tests {
    use jiff::civil::time;
    use mentalibra_core::run::{RunState, RunStepState};

    use mentalibra_core::{
        household::RoutineId, routine::Routine, routine_document_mapper::RoutineDocumentMapper,
    };

    use super::*;
    use crate::{
        dialog::{RoutineFilter, RoutineInput, StepInput},
        routine_interactors::RoutineInteractors,
        setup_interactors::test_data::*,
        today_interactors::TodayInteractors,
    };

    struct Fixture {
        _device: TestDevice,
        session: Session,
        routines: RoutineInteractors,
        runs: RunInteractors,
        today: TodayInteractors,
        key: RunKey,
        step_ids: Vec<String>,
    }

    /// A household with one routine that ends in 25 minutes and began 35
    /// minutes ago.
    fn with_routine() -> Fixture {
        let device = TestDevice::new();
        let session = Session::default();
        let mut app = device.launch_app(&session);
        app.create_household(&draft(), PIN).unwrap();
        let folder = device.folder.path();
        let notices = SyncNotices::default();
        let queue = unheard_queue;
        let routines = RoutineInteractors::new(folder, session.clone(), queue(), notices.clone());
        let runs = RunInteractors::new(folder, session.clone(), queue(), notices.clone());
        let today = TodayInteractors::new(folder, session.clone(), queue(), notices);
        let me = routines.show_routines(RoutineFilter::Active).persons[0]
            .person_id
            .clone();
        let mut goal = ClockProvider::read_clock();
        goal.unix_millis += 25 * 60_000;
        let zone = ClockProvider::read_local_time().time_zone;
        let goal =
            mentalibra_core::time_zone_conversion::TimeZoneConversion::to_datetime(goal, &zone)
                .unwrap();
        let step = |title: &str| StepInput {
            step_id: None,
            title: title.into(),
            minutes: 30,
            is_break: false,
        };
        let input = RoutineInput {
            title: "Evening".into(),
            goal_time: goal.time(),
            time_zone: None,
            weekdays: (1..=7).collect(),
            steps: vec![step("Cook"), step("Eat")],
            member_ids: vec![me],
            person_ids: Vec::new(),
            lead_minutes: 15,
            holds_back: true,
            paused_until: None,
        };
        routines.create_routine(input).unwrap();
        let row = routines.show_routines(RoutineFilter::Active).rows.remove(0);
        let steps = row.draft.steps.into_iter();
        Fixture {
            _device: device,
            session,
            routines,
            runs,
            today,
            key: RunKey {
                routine_id: row.routine_id,
                day: goal.date(),
            },
            step_ids: steps.map(|step| step.step_id.unwrap()).collect(),
        }
    }

    impl Fixture {
        fn show(&self) -> RunSummary {
            self.runs.show_run(&self.key).unwrap()
        }

        fn states(&self) -> (RunState, Vec<RunStepState>) {
            let run = self.show();
            let steps = run.steps.iter().map(|row| row.state);
            (run.state, steps.collect())
        }
    }

    const SAVED: ChangeRunOutcome = ChangeRunOutcome::Saved;

    use RunStepState::{Ahead, Current, Done, LeftOut};

    #[test]
    fn a_run_goes_from_step_to_step() {
        let fixture = with_routine();
        let (runs, key, steps) = (&fixture.runs, &fixture.key, &fixture.step_ids);
        assert_eq!(fixture.states(), (RunState::Planned, vec![Ahead, Ahead]));
        assert_eq!(fixture.show().expected_time, None);
        assert_eq!(runs.start_step(key, &steps[0]).unwrap(), SAVED);
        assert_eq!(fixture.states(), (RunState::Running, vec![Current, Ahead]));
        assert!(fixture.show().expected_time.is_some());
        assert_eq!(runs.start_step(key, &steps[1]).unwrap(), SAVED);
        assert_eq!(fixture.states(), (RunState::Running, vec![Done, Current]));
        assert_eq!(runs.undo_step(key, &steps[1]).unwrap(), SAVED);
        assert_eq!(fixture.states(), (RunState::Running, vec![Current, Ahead]));
        assert_eq!(runs.finish_run(key).unwrap(), SAVED);
        assert_eq!(fixture.states(), (RunState::Finished, vec![Done, LeftOut]));
    }

    #[test]
    fn more_time_shows_at_once() {
        let fixture = with_routine();
        let (runs, key, steps) = (&fixture.runs, &fixture.key, &fixture.step_ids);
        runs.start_step(key, &steps[1]).unwrap();
        for _ in 0..2 {
            assert_eq!(runs.extend_step(key, &steps[1], 30).unwrap(), SAVED);
        }
        let run = fixture.show();
        assert_eq!((run.steps[1].extra_minutes, run.spare_minutes), (30, None));
        assert!(run.expected_time.is_some());
    }

    #[test]
    fn today_shows_a_run_until_it_is_over() {
        let fixture = with_routine();
        let (runs, key) = (&fixture.runs, &fixture.key);
        let shown = || fixture.today.show_today().routines;
        assert_eq!(shown(), [fixture.show()]);
        assert_eq!(runs.skip_run(key).unwrap(), SAVED);
        assert_eq!(shown()[0].state, RunState::Skipped);
        runs.start_step(key, &fixture.step_ids[0]).unwrap();
        assert_eq!(shown()[0].state, RunState::Running);
        runs.finish_run(key).unwrap();
        assert!(shown().is_empty());
    }

    #[test]
    fn what_is_gone_is_missing() {
        let fixture = with_routine();
        let (runs, key, steps) = (&fixture.runs, &fixture.key, &fixture.step_ids);
        let missing = ChangeRunOutcome::Missing;
        // Nothing has begun.
        assert_eq!(runs.finish_run(key).unwrap(), missing);
        let unknown = "7".repeat(32);
        for step_id in [unknown.as_str(), "nonsense"] {
            assert_eq!(runs.start_step(key, step_id).unwrap(), missing);
            assert_eq!(runs.extend_step(key, step_id, 10).unwrap(), missing);
        }
        assert_eq!(runs.undo_step(key, "nonsense").unwrap(), missing);
        assert_eq!(runs.extend_step(key, &steps[0], 0).unwrap(), missing);
        fixture.routines.delete_routine(&key.routine_id).unwrap();
        let gone = [key.routine_id.clone(), unknown, "nonsense".into()];
        for routine_id in gone {
            let key = RunKey {
                routine_id,
                day: key.day,
            };
            assert_eq!(runs.show_run(&key), None);
            assert_eq!(runs.start_step(&key, &steps[0]).unwrap(), missing);
            assert_eq!(runs.undo_step(&key, &steps[0]).unwrap(), missing);
            assert_eq!(runs.extend_step(&key, &steps[0], 5).unwrap(), missing);
            assert_eq!(runs.finish_run(&key).unwrap(), missing);
            assert_eq!(runs.skip_run(&key).unwrap(), missing);
        }
    }

    #[test]
    fn a_summary_names_times_where_the_routine_belongs() {
        let fixture = with_routine();
        assert_eq!(fixture.show().other_time_zone, None, "it belongs here");
        // Somebody created it elsewhere.
        let family = fixture.session.read_open_household().into_family_area();
        let area_id = family.document.area_id;
        let routine_id = RoutineId::from_bytes([9; 16]);
        let routine = Routine {
            routine_id,
            goal_time: time(20, 0, 0, 0),
            time_zone: "Asia/Kathmandu".into(),
            ..RoutineDocumentMapper::list(&family.document).remove(0)
        };
        let document = RoutineDocumentMapper::write(family.document, &routine);
        fixture.session.change_open_area(area_id, |_| document);
        let key = RunKey {
            routine_id: routine_id.to_string(),
            ..fixture.key
        };
        let run = fixture.runs.show_run(&key).unwrap();
        let begins: Vec<_> = run.steps.iter().map(|row| row.step.begins).collect();
        assert_eq!(begins, [time(19, 0, 0, 0), time(19, 30, 0, 0)]);
        assert_eq!(run.goal_time, time(20, 0, 0, 0));
        assert_eq!(run.other_time_zone.as_deref(), Some("Asia/Kathmandu"));
    }
}
