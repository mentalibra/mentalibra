//! What the page of the routines can do.

use std::path::Path;

use mentalibra_core::{
    household::{RoutineId, StepId},
    routine::{Routine, RoutineTimes},
    routine_draft::{RoutineDraft, RoutineEdit},
    routine_factory::RoutineFactory,
    routine_review::RoutineReview,
    routine_rules::RoutineRules,
    routine_schedule::RoutineSchedule,
    routine_update::RoutineUpdate,
};
use mentalibra_store::{
    area_store::AreaStore, household_file_provider::HouseholdFileProvider, save_error::SaveError,
    secret_provider::SecretProvider,
};

use crate::{
    area_changes::AreaChanges,
    clock_provider::ClockProvider,
    dialog::{
        CreateRoutineOutcome, PreviewRoutineOutcome, RoutineEditInput, RoutineFilter, RoutineInput,
        RoutinesSummary,
    },
    household_persons::HouseholdPersons,
    household_routines::{ChangeRoutineOutcome, HouseholdRoutines},
    household_runs::HouseholdRuns,
    routine_overview::RoutineOverview,
    session::Session,
    sync_notices::SyncNotices,
    sync_queue::SyncQueue,
};

/// Shows, creates, changes and deletes routines.
#[derive(Debug)]
pub struct RoutineInteractors {
    persons: HouseholdPersons,
    routines: HouseholdRoutines,
    runs: HouseholdRuns,
}

impl RoutineInteractors {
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
            routines: HouseholdRoutines::new(session.clone(), area_changes.clone()),
            runs: HouseholdRuns::new(session, area_changes),
        }
    }

    /// # Panics
    /// If the household is locked.
    pub fn show_routines(&self, filter: RoutineFilter) -> RoutinesSummary {
        let local_time = ClockProvider::read_local_time();
        let persons = self.persons.list_names();
        let routines = RoutineOverview::select(filter, self.routines.list());
        let runs = self.runs.list_recent(&routines, local_time.today);
        let suggest = |routine: &Routine| RoutineReview::find(routine, &runs, &local_time);
        let suggestions: Vec<_> = routines.iter().map(suggest).collect();
        let routines = routines.iter().zip(suggestions);
        RoutinesSummary {
            filter,
            rows: RoutineOverview::build(routines, &persons, &local_time),
            persons,
        }
    }

    /// When each step begins, without saving anything. The titles may still be
    /// missing.
    pub fn preview_routine(input: RoutineInput) -> PreviewRoutineOutcome {
        let local_time = ClockProvider::read_local_time();
        let time_zone = input.time_zone.clone().unwrap_or(local_time.time_zone);
        let draft = to_draft(input);
        if let Err(problem) = RoutineRules::check_times(&draft.steps) {
            return PreviewRoutineOutcome::Invalid(problem);
        }
        let times = RoutineTimes {
            goal_time: draft.goal_time,
            time_zone,
            steps: draft.steps,
        };
        let steps = RoutineSchedule::plan(&times, local_time.today).unwrap_or_default();
        PreviewRoutineOutcome::Planned(RoutineOverview::list_steps(&steps, &times.time_zone))
    }

    pub fn create_routine(&self, input: RoutineInput) -> Result<CreateRoutineOutcome, SaveError> {
        let draft = to_draft(input);
        if let Err(problem) = RoutineRules::check(&draft) {
            return Ok(CreateRoutineOutcome::Invalid(problem));
        }
        let routine_id = SecretProvider::draw_routine_id();
        let routine = RoutineFactory::create(draft, routine_id, &ClockProvider::read_local_time());
        self.routines.save(&routine)?;
        Ok(CreateRoutineOutcome::Saved)
    }

    /// Changes a routine that is still as the form showed it.
    pub fn edit_routine(&self, input: RoutineEditInput) -> Result<ChangeRoutineOutcome, SaveError> {
        let Some(routine_id) = RoutineId::parse(&input.routine_id) else {
            return Ok(ChangeRoutineOutcome::Missing);
        };
        let edit = RoutineEdit {
            routine_id,
            before: to_draft(input.before),
            after: to_draft(input.after),
        };
        if let Err(problem) = RoutineRules::check(&edit.after) {
            return Ok(ChangeRoutineOutcome::Invalid(problem));
        }
        self.routines
            .change(routine_id, |routine| RoutineUpdate::apply(routine, edit))
    }

    pub fn delete_routine(&self, routine_id: &str) -> Result<ChangeRoutineOutcome, SaveError> {
        let local_time = ClockProvider::read_local_time();
        match RoutineId::parse(routine_id) {
            Some(routine_id) => self.routines.change(routine_id, |routine| {
                Some(RoutineUpdate::trash(routine, &local_time))
            }),
            None => Ok(ChangeRoutineOutcome::Missing),
        }
    }

    /// Keeps quiet for four weeks, for everybody: the routine belongs to all.
    pub fn decline_suggestion(&self, routine_id: &str) -> Result<ChangeRoutineOutcome, SaveError> {
        let local_time = ClockProvider::read_local_time();
        match RoutineId::parse(routine_id) {
            Some(routine_id) => self.routines.change(routine_id, |routine| {
                Some(RoutineUpdate::decline_suggestion(routine, &local_time))
            }),
            None => Ok(ChangeRoutineOutcome::Missing),
        }
    }

    /// Brings a routine back from the trash.
    pub fn restore_routine(&self, routine_id: &str) -> Result<ChangeRoutineOutcome, SaveError> {
        match RoutineId::parse(routine_id) {
            Some(routine_id) => self
                .routines
                .change(routine_id, |routine| Some(RoutineUpdate::restore(routine))),
            None => Ok(ChangeRoutineOutcome::Missing),
        }
    }
}

/// New steps get an identifier, all others keep theirs.
fn to_draft(mut input: RoutineInput) -> RoutineDraft {
    for step in &mut input.steps {
        let known = step.step_id.as_deref().and_then(StepId::parse);
        let step_id = known.unwrap_or_else(SecretProvider::draw_step_id);
        step.step_id = Some(step_id.to_string());
    }
    input.into()
}

#[cfg(test)]
mod tests {
    use jiff::{
        ToSpan,
        civil::{Date, time},
    };
    use mentalibra_core::{
        household::Timestamp, routine_document_mapper::RoutineDocumentMapper,
        routine_draft::RoutineProblem, run_document_mapper::RunDocumentMapper,
        run_update::RunUpdate,
    };

    use super::*;
    use crate::{
        dialog::{RoutineRow, StepInput, SuggestionRow},
        setup_interactors::test_data::*,
    };

    struct Fixture {
        device: TestDevice,
        session: Session,
        routines: RoutineInteractors,
    }

    /// A founded household, open in the session.
    fn founded() -> Fixture {
        let device = TestDevice::new();
        let session = Session::default();
        let mut app = device.launch_app(&session);
        app.create_household(&draft(), PIN).unwrap();
        open(device, session)
    }

    fn open(device: TestDevice, session: Session) -> Fixture {
        let folder = device.folder.path();
        let notices = SyncNotices::default();
        Fixture {
            routines: RoutineInteractors::new(folder, session.clone(), unheard_queue(), notices),
            device,
            session,
        }
    }

    const SAVED: ChangeRoutineOutcome = ChangeRoutineOutcome::Saved;

    fn step(title: &str, minutes: u16) -> StepInput {
        StepInput {
            step_id: None,
            title: title.into(),
            minutes,
            is_break: false,
        }
    }

    impl Fixture {
        fn input(&self, title: &str) -> RoutineInput {
            RoutineInput {
                title: title.into(),
                goal_time: time(20, 0, 0, 0),
                time_zone: None,
                weekdays: vec![1, 2, 3, 4, 5, 6, 7],
                steps: vec![step("Cook", 30), step("Eat", 40)],
                member_ids: vec![self.routines.persons.find_own().to_string()],
                person_ids: vec![self.routines.persons.find_own().to_string()],
                lead_minutes: 15,
                holds_back: true,
                paused_until: None,
            }
        }

        fn create(&self, input: RoutineInput) {
            let outcome = self.routines.create_routine(input).unwrap();
            assert_eq!(outcome, CreateRoutineOutcome::Saved);
        }

        fn rows(&self, filter: RoutineFilter) -> Vec<RoutineRow> {
            self.routines.show_routines(filter).rows
        }

        fn edit(&self, row: &RoutineRow, after: RoutineInput) -> ChangeRoutineOutcome {
            let input = RoutineEditInput {
                routine_id: row.routine_id.clone(),
                before: row.draft.clone(),
                after,
            };
            self.routines.edit_routine(input).unwrap()
        }

        /// What another device writes, whatever it is.
        fn receive(&self, change: impl FnOnce(Routine) -> Routine) {
            let family = self.session.read_open_household().into_family_area();
            let mut document = family.document;
            let routine = RoutineDocumentMapper::list(&document).remove(0);
            document = RoutineDocumentMapper::write(document, &change(routine));
            let area_id = document.area_id;
            self.session.change_open_area(area_id, |_| document);
        }

        /// What somebody tapped on one of the last days: how many minutes
        /// later than planned they began, and how long the first step took.
        fn tap(&self, days_ago: i32, late: i64, minutes: i64) {
            let family = self.session.read_open_household().into_family_area();
            let mut document = family.document;
            let routine = RoutineDocumentMapper::list(&document).remove(0);
            let today = ClockProvider::read_local_time().today;
            let day = today.checked_sub(days_ago.days()).unwrap();
            let run = HouseholdRuns::read(&document, &routine, day).unwrap();
            let steps = run.plan.steps.clone();
            let planned = steps.iter().map(|step| i64::from(step.minutes));
            let begins = run.plan.goal.unix_millis - planned.sum::<i64>() * 60_000;
            let at = |minutes: i64| Timestamp {
                unix_millis: begins + minutes * 60_000,
            };
            let run = RunUpdate::start_step(run, steps[0].step_id, at(late)).unwrap();
            let run = RunUpdate::start_step(run, steps[1].step_id, at(late + minutes)).unwrap();
            document = RunDocumentMapper::write(document, &run);
            let area_id = document.area_id;
            self.session.change_open_area(area_id, |_| document);
        }

        fn suggestion(&self) -> Option<SuggestionRow> {
            self.rows(RoutineFilter::Active).remove(0).suggestion
        }
    }

    #[test]
    fn a_routine_is_there_after_a_restart() {
        let fixture = founded();
        fixture.create(fixture.input(" Evening "));
        let session = Session::default();
        let mut app = fixture.device.launch_app(&session);
        app.start();
        app.unlock_app(PIN).unwrap();
        let restarted = open(fixture.device, session);
        let summary = restarted.routines.show_routines(RoutineFilter::Active);
        let own_name = summary.persons[0].name.clone();
        let row = &summary.rows[0];
        assert_eq!((row.title.as_str(), summary.rows.len()), ("Evening", 1));
        assert_eq!(row.starts_at, Some(time(18, 50, 0, 0)));
        assert_eq!(row.person_names, [own_name]);
        assert!(row.is_readable && row.other_steps.is_empty());
        assert_eq!((&row.other_time_zone, row.paused_until), (&None, None));
    }

    #[test]
    fn routines_come_in_the_order_of_the_day() {
        let fixture = founded();
        for (title, hour) in [("Evening", 20), ("Morning", 8), ("Homework", 15)] {
            fixture.create(RoutineInput {
                goal_time: time(hour, 0, 0, 0),
                ..fixture.input(title)
            });
        }
        let titles = fixture.rows(RoutineFilter::Active).into_iter();
        let titles: Vec<_> = titles.map(|row| row.title).collect();
        assert_eq!(titles, ["Morning", "Homework", "Evening"]);
    }

    #[test]
    fn an_edit_keeps_known_steps_and_names_new_ones() {
        let fixture = founded();
        fixture.create(fixture.input("Evening"));
        let row = fixture.rows(RoutineFilter::Active).remove(0);
        let mut after = row.draft.clone();
        after.steps.swap(0, 1);
        after.steps[0].title = "Supper".into();
        after.steps.push(step("Read", 30));
        assert_eq!(fixture.edit(&row, after), SAVED);
        let edited = fixture.rows(RoutineFilter::Active).remove(0);
        let ids = |row: &RoutineRow| -> Vec<_> {
            let steps = row.draft.steps.iter();
            steps.map(|step| step.step_id.clone().unwrap()).collect()
        };
        let (before, after) = (ids(&row), ids(&edited));
        assert_eq!(after[..2], [before[1].clone(), before[0].clone()]);
        assert!(!before.contains(&after[2]));
        assert_eq!(edited.starts_at, Some(time(18, 20, 0, 0)));
    }

    #[test]
    fn whoever_saw_something_else_does_not_undo_it() {
        let fixture = founded();
        fixture.create(fixture.input("Evening"));
        let row = fixture.rows(RoutineFilter::Active).remove(0);
        let later = RoutineInput {
            goal_time: time(21, 0, 0, 0),
            ..row.draft.clone()
        };
        assert_eq!(fixture.edit(&row, later), SAVED);
        let renamed = fixture.input("Bedtime");
        let outcome = fixture.edit(&row, renamed);
        assert_eq!(outcome, ChangeRoutineOutcome::Outdated);
        let now = fixture.rows(RoutineFilter::Active).remove(0);
        assert_eq!(now.title, "Evening");
    }

    #[test]
    fn what_cannot_be_saved_says_why() {
        let fixture = founded();
        let untitled = fixture.routines.create_routine(fixture.input(" "));
        let expected = CreateRoutineOutcome::Invalid(RoutineProblem::TitleMissing);
        assert_eq!(untitled.unwrap(), expected);
        fixture.create(fixture.input("Evening"));
        let row = fixture.rows(RoutineFilter::Active).remove(0);
        let without_steps = RoutineInput {
            steps: Vec::new(),
            ..row.draft.clone()
        };
        let expected = ChangeRoutineOutcome::Invalid(RoutineProblem::NoStep);
        assert_eq!(fixture.edit(&row, without_steps), expected);
        for routine_id in ["nonsense", &"0".repeat(32)] {
            for outcome in [
                fixture.routines.delete_routine(routine_id),
                fixture.routines.restore_routine(routine_id),
                fixture.routines.edit_routine(RoutineEditInput {
                    routine_id: routine_id.into(),
                    before: row.draft.clone(),
                    after: row.draft.clone(),
                }),
            ] {
                assert_eq!(outcome.unwrap(), ChangeRoutineOutcome::Missing);
            }
        }
    }

    #[test]
    fn a_deleted_routine_comes_back_as_it_was() {
        let fixture = founded();
        fixture.create(fixture.input("Evening"));
        let before = fixture.rows(RoutineFilter::Active);
        let routine_id = &before[0].routine_id;
        let deleted = fixture.routines.delete_routine(routine_id);
        assert_eq!(deleted.unwrap(), SAVED);
        assert!(fixture.rows(RoutineFilter::Active).is_empty());
        assert_eq!(fixture.rows(RoutineFilter::Trash), before);
        let restored = fixture.routines.restore_routine(routine_id);
        assert_eq!(restored.unwrap(), SAVED);
        assert_eq!(fixture.rows(RoutineFilter::Active), before);
        assert!(fixture.rows(RoutineFilter::Trash).is_empty());
    }

    #[test]
    fn the_form_shows_when_each_step_begins() {
        let fixture = founded();
        let mut input = fixture.input("");
        input.steps[1].title = String::new();
        let PreviewRoutineOutcome::Planned(rows) =
            RoutineInteractors::preview_routine(input.clone())
        else {
            panic!("nothing was planned")
        };
        let begins: Vec<_> = rows.iter().map(|row| row.begins).collect();
        assert_eq!(begins, [time(18, 50, 0, 0), time(19, 20, 0, 0)]);
        input.steps[0].minutes = 0;
        let expected = PreviewRoutineOutcome::Invalid(RoutineProblem::MinutesOutOfRange);
        assert_eq!(RoutineInteractors::preview_routine(input), expected);
    }

    #[test]
    fn a_routine_from_elsewhere_names_its_time_zone() {
        let fixture = founded();
        fixture.create(fixture.input("Evening"));
        let zone = "Asia/Kathmandu";
        fixture.receive(|routine| Routine {
            routine_id: SecretProvider::draw_routine_id(),
            time_zone: zone.into(),
            trashed_at: None,
            ..routine
        });
        let rows = fixture.rows(RoutineFilter::Active).into_iter();
        let mut abroad = rows.filter(|row| row.other_time_zone.is_some());
        let abroad = abroad.next().unwrap();
        assert_eq!(abroad.other_time_zone.as_deref(), Some(zone));
        // The clock on the wall there.
        assert_eq!(abroad.starts_at, Some(time(18, 50, 0, 0)));
        let RoutineInput { time_zone, .. } = abroad.draft;
        assert_eq!(time_zone.as_deref(), Some(zone));
    }

    #[test]
    fn a_broken_routine_is_shown_and_can_be_deleted() {
        let fixture = founded();
        fixture.create(fixture.input("Evening"));
        fixture.receive(|routine| Routine {
            steps: Vec::new(),
            other_steps: Vec::new(),
            ..routine
        });
        let row = fixture.rows(RoutineFilter::Active).remove(0);
        assert_eq!((row.is_readable, row.starts_at), (false, None));
        let deleted = fixture.routines.delete_routine(&row.routine_id);
        assert_eq!(deleted.unwrap(), SAVED);
    }

    #[test]
    fn a_pause_is_only_named_while_it_lasts() {
        let fixture = founded();
        let paused = |last_day| RoutineInput {
            paused_until: Some(last_day),
            ..fixture.input("Evening")
        };
        fixture.create(paused(Date::constant(2020, 1, 1)));
        fixture.create(paused(Date::MAX));
        let rows = fixture.rows(RoutineFilter::Active).into_iter();
        let mut pauses: Vec<_> = rows.map(|row| row.paused_until).collect();
        pauses.sort();
        assert_eq!(pauses, [None, Some(Date::MAX)]);
    }

    #[test]
    fn either_version_of_the_steps_can_be_chosen() {
        for takes_other in [true, false] {
            choose_version(takes_other);
        }
    }

    fn choose_version(takes_other: bool) {
        let fixture = founded();
        fixture.create(fixture.input("Evening"));
        let family = fixture.session.read_open_household().into_family_area();
        let mut document = family.document;
        let area_id = document.area_id;
        let routine = RoutineDocumentMapper::list(&document).remove(0);
        let versions = [50, 60].map(|minutes| {
            let mut routine = routine.clone();
            routine.steps[0].minutes = minutes;
            let copy = mentalibra_core::household::AreaDocument {
                area_id,
                document: document.document.fork(),
            };
            RoutineDocumentMapper::write(copy, &routine)
        });
        for mut version in versions {
            document.document.merge(&mut version.document).unwrap();
        }
        fixture.session.change_open_area(area_id, |_| document);

        let row = fixture.rows(RoutineFilter::Active).remove(0);
        let minutes = |steps: &[StepInput]| steps[0].minutes;
        let (counting, other) = (minutes(&row.draft.steps), minutes(&row.other_steps));
        assert_eq!(counting + other, 110);
        let (steps, expected) = if takes_other {
            (row.other_steps.clone(), other)
        } else {
            (row.draft.steps.clone(), counting)
        };
        let chosen = RoutineInput {
            steps,
            ..row.draft.clone()
        };
        assert_eq!(fixture.edit(&row, chosen), SAVED);
        let row = fixture.rows(RoutineFilter::Active).remove(0);
        assert_eq!(minutes(&row.draft.steps), expected);
        assert!(row.other_steps.is_empty());
    }

    #[test]
    fn a_longer_step_is_suggested_until_somebody_declines() {
        let fixture = founded();
        fixture.create(fixture.input("Evening"));
        // Three evenings that count, and one that is too long ago.
        for days_ago in [1, 2, 56, 57] {
            fixture.tap(days_ago, 0, 45);
        }
        assert_eq!(fixture.suggestion(), None);
        fixture.tap(3, 0, 45);
        let row = fixture.rows(RoutineFilter::Active).remove(0);
        let expected = SuggestionRow::LongerStep {
            step_id: row.draft.steps[0].step_id.clone().unwrap(),
            title: "Cook".into(),
            minutes: 45,
            starts_at: time(18, 35, 0, 0),
        };
        assert_eq!(row.suggestion, Some(expected));
        let decline = |id: &str| fixture.routines.decline_suggestion(id).unwrap();
        assert_eq!(decline(&row.routine_id), SAVED);
        assert_eq!(fixture.suggestion(), None);
        assert_eq!(decline("no routine"), ChangeRoutineOutcome::Missing);
        assert_eq!(decline(&"ab".repeat(16)), ChangeRoutineOutcome::Missing);
    }

    #[test]
    fn a_run_counts_from_the_day_before_it() {
        let fixture = founded();
        fixture.create(fixture.input("Evening"));
        fixture.tap(0, 0, 45);
        let routines = fixture.routines.routines.list();
        let today = ClockProvider::read_local_time().today;
        let count = |days_later: i32| {
            let day = today.checked_add(days_later.days()).unwrap();
            fixture.routines.runs.list_recent(&routines, day).len()
        };
        // Elsewhere it may be the next day already.
        assert_eq!([-2, -1, 0, 56, 57].map(count), [0, 1, 1, 1, 0]);
    }

    #[test]
    fn a_later_start_is_suggested_with_the_goal_it_leads_to() {
        let fixture = founded();
        fixture.create(fixture.input("Evening"));
        for days_ago in 1..5 {
            fixture.tap(days_ago, 25, 30);
        }
        let expected = SuggestionRow::LaterStart {
            usual_start: time(19, 15, 0, 0),
            goal_time: time(20, 25, 0, 0),
        };
        assert_eq!(fixture.suggestion(), Some(expected));
    }
}
