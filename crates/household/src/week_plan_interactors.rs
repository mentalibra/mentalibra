//! What the page with the plan of a week can do.

use std::path::Path;

use mentalibra_core::{
    household::{EventId, RoutineId},
    plan_symbol_rules::PlanSymbolRules,
    routine::Routine,
    week_plan::{PlanSymbol, WeekPlanSources},
    week_plan_factory::WeekPlanFactory,
};
use mentalibra_store::{
    area_store::AreaStore, household_file_provider::HouseholdFileProvider, save_error::SaveError,
};

use crate::{
    area_changes::AreaChanges,
    clock_provider::ClockProvider,
    dialog::{
        ChooseSymbolOutcome, SymbolChoice, SymbolTargetInput, WeekPlanChoice, WeekPlanSummary,
    },
    household_events::{ChangeEventOutcome, HouseholdEvents},
    household_persons::HouseholdPersons,
    household_routines::{ChangeRoutineOutcome, HouseholdRoutines},
    session::Session,
    sync_notices::SyncNotices,
    sync_queue::SyncQueue,
};

/// Shows the plan and changes its pictures. Everything else in it is changed
/// where it belongs.
#[derive(Debug)]
pub struct WeekPlanInteractors {
    events: HouseholdEvents,
    persons: HouseholdPersons,
    routines: HouseholdRoutines,
}

impl WeekPlanInteractors {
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
            events: HouseholdEvents::new(session.clone(), area_changes.clone()),
            persons: HouseholdPersons::new(session.clone(), area_changes.clone()),
            routines: HouseholdRoutines::new(session, area_changes),
        }
    }

    /// # Panics
    /// If the household is locked.
    pub fn show_week_plan(&self, choice: WeekPlanChoice) -> WeekPlanSummary {
        let local_time = ClockProvider::read_local_time();
        let persons = self.persons.list_names();
        let sources = WeekPlanSources {
            me: self.persons.find_own(),
            routines: self.routines.list(),
            events: self.events.list(),
            event_symbols: self.events.list_symbols(),
        };
        let days = WeekPlanFactory::create(&choice.into(), sources, &local_time);
        let days = days.into_iter().map(|day| (day, &persons[..]).into());
        WeekPlanSummary {
            days: days.collect(),
            persons,
            today: local_time.today,
        }
    }

    pub fn choose_symbol(&self, choice: SymbolChoice) -> Result<ChooseSymbolOutcome, SaveError> {
        let SymbolChoice { target, symbol } = choice;
        let is_possible = symbol.as_deref().is_none_or(PlanSymbolRules::is_possible);
        let symbol = symbol.map(PlanSymbol);
        let is_saved = is_possible
            && match target {
                SymbolTargetInput::Event(id) => match EventId::parse(&id) {
                    Some(event_id) => {
                        let outcome = self.events.set_symbol(event_id, symbol.as_ref())?;
                        outcome == ChangeEventOutcome::Saved
                    }
                    None => false,
                },
                SymbolTargetInput::Routine(id) => match RoutineId::parse(&id) {
                    Some(routine_id) => {
                        let change = |routine| Some(Routine { symbol, ..routine });
                        let outcome = self.routines.change(routine_id, change)?;
                        outcome == ChangeRoutineOutcome::Saved
                    }
                    None => false,
                },
            };
        Ok(if is_saved {
            ChooseSymbolOutcome::Saved
        } else {
            ChooseSymbolOutcome::Missing
        })
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use jiff::civil::{Time, date, time};
    use mentalibra_core::{
        event::{BusyReason, EventTime},
        event_draft::EventVisibility,
    };

    use super::*;
    use crate::{
        calendar_interactors::{CalendarInteractors, CreateEventOutcome},
        dialog::{
            CreateRoutineOutcome, EventInput, EventRhythmInput, RhythmInput, RhythmUnit,
            RoutineInput, StepInput, WeekPlanRow,
        },
        routine_interactors::RoutineInteractors,
        setup_interactors::test_data::*,
    };

    struct Fixture {
        device: TestDevice,
        week_plan: WeekPlanInteractors,
        calendar: CalendarInteractors,
        routines: RoutineInteractors,
    }

    /// A founded household, open in the session.
    fn founded() -> Fixture {
        let device = TestDevice::new();
        let session = Session::default();
        let mut app = device.launch_app(&session);
        app.create_household(&draft(), PIN).unwrap();
        let folder = device.folder.path();
        let notices = SyncNotices::default;
        let queue = unheard_queue;
        Fixture {
            week_plan: WeekPlanInteractors::new(folder, session.clone(), queue(), notices()),
            calendar: CalendarInteractors::new(folder, session.clone(), queue(), notices()),
            routines: RoutineInteractors::new(folder, session.clone(), queue(), notices()),
            device,
        }
    }

    const USUAL: WeekPlanChoice = WeekPlanChoice {
        person_ids: Vec::new(),
        with_unassigned: true,
        week_of: None,
    };

    impl Fixture {
        fn show(&self, choice: WeekPlanChoice) -> WeekPlanSummary {
            self.week_plan.show_week_plan(choice)
        }

        fn list_rows(&self, choice: WeekPlanChoice) -> Vec<WeekPlanRow> {
            let days = self.show(choice).days.into_iter();
            let parts = days.flat_map(|day| [day.morning, day.afternoon, day.evening]);
            parts.flatten().collect()
        }

        /// Every Tuesday, since long ago.
        fn create_event(&self, title: &str, visibility: EventVisibility) {
            let day = date(2026, 1, 6);
            let input = EventInput {
                title: title.into(),
                place: None,
                time: EventTime::AllDay {
                    first_day: day,
                    last_day: day,
                },
                rhythm: Some(EventRhythmInput {
                    rhythm: RhythmInput {
                        every: 1,
                        unit: RhythmUnit::Weeks,
                        weekdays: vec![2],
                    },
                    last_date: None,
                }),
                person_ids: Vec::new(),
                visibility,
                busy_reason: BusyReason::BusyOnly,
            };
            let outcome = self.calendar.create_event(input).unwrap();
            assert_eq!(outcome, CreateEventOutcome::Saved);
        }

        /// On Mondays, for me.
        fn create_routine(&self, title: &str, goal_time: Time) {
            let me = self.show(USUAL).persons[0].person_id.clone();
            let input = RoutineInput {
                title: title.into(),
                goal_time,
                time_zone: None,
                weekdays: vec![1],
                steps: vec![StepInput {
                    step_id: None,
                    title: "Cook".into(),
                    minutes: 30,
                    is_break: false,
                }],
                member_ids: vec![me.clone()],
                person_ids: vec![me],
                lead_minutes: 15,
                holds_back: true,
                paused_until: None,
            };
            let outcome = self.routines.create_routine(input).unwrap();
            assert_eq!(outcome, CreateRoutineOutcome::Saved);
        }

        fn choose(&self, target: &SymbolTargetInput, symbol: Option<&str>) -> ChooseSymbolOutcome {
            let choice = SymbolChoice {
                target: target.clone(),
                symbol: symbol.map(Into::into),
            };
            self.week_plan.choose_symbol(choice).unwrap()
        }

        fn list_symbols(&self) -> Vec<Option<String>> {
            let rows = self.list_rows(USUAL).into_iter();
            rows.map(|row| row.symbol).collect()
        }
    }

    #[test]
    fn the_plan_has_routines_and_shared_events() {
        let fixture = founded();
        fixture.create_event("Swimming", EventVisibility::Shared);
        fixture.create_event("Therapy", EventVisibility::Private);
        fixture.create_event("Surprise", EventVisibility::BusyOnly);
        fixture.create_routine("Morning", time(7, 30, 0, 0));
        fixture.create_routine("Homework", time(15, 0, 0, 0));
        fixture.create_routine("Evening", time(20, 0, 0, 0));
        let WeekPlanSummary { persons, days, .. } = fixture.show(USUAL);
        let titles = |rows: &[WeekPlanRow]| -> Vec<String> {
            rows.iter().map(|row| row.title.clone()).collect()
        };
        assert_eq!(days.len(), 7);
        assert_eq!(titles(&days[0].morning), ["Morning"]);
        assert_eq!(titles(&days[0].afternoon), ["Homework"]);
        assert_eq!(titles(&days[0].evening), ["Evening"]);
        assert_eq!(titles(&days[1].morning), ["Swimming"]);
        assert_eq!(fixture.list_rows(USUAL).len(), 4);
        let routine = &days[0].morning[0];
        assert_eq!(routine.time, Some(time(7, 30, 0, 0)));
        assert_eq!(routine.every_weeks, 1);
        assert_eq!(routine.person_names, [persons[0].name.clone()]);
        assert!(days[1].morning[0].person_names.is_empty());
    }

    #[test]
    fn the_plan_can_be_for_some_persons_only() {
        let fixture = founded();
        fixture.create_event("Swimming", EventVisibility::Shared);
        fixture.create_routine("Evening", time(20, 0, 0, 0));
        let me = fixture.show(USUAL).persons[0].person_id.clone();
        let count = |person_id: &str, with_unassigned| {
            let choice = WeekPlanChoice {
                person_ids: vec![person_id.into()],
                with_unassigned,
                week_of: None,
            };
            fixture.list_rows(choice).len()
        };
        assert_eq!(count(&me, false), 1);
        assert_eq!(count(&me, true), 2);
    }

    #[test]
    fn a_chosen_week_is_shown_as_it_is() {
        let fixture = founded();
        fixture.create_event("Swimming", EventVisibility::Shared);
        let count = |week_of| {
            let week_of = Some(week_of);
            fixture.list_rows(WeekPlanChoice { week_of, ..USUAL }).len()
        };
        assert_eq!(count(date(2026, 1, 5)), 1);
        assert_eq!(count(date(2026, 1, 4)), 0);
    }

    #[test]
    fn a_picture_is_chosen_and_taken_away() {
        let fixture = founded();
        fixture.create_event("Swimming", EventVisibility::Shared);
        fixture.create_routine("Evening", time(20, 0, 0, 0));
        let rows = fixture.list_rows(USUAL);
        assert_eq!(fixture.list_symbols(), [None, None]);
        for (row, symbol) in rows.iter().zip(["sleep", "swimming"]) {
            let outcome = fixture.choose(&row.target, Some(symbol));
            assert_eq!(outcome, ChooseSymbolOutcome::Saved);
        }
        let chosen = [Some("sleep".into()), Some("swimming".into())];
        assert_eq!(fixture.list_symbols(), chosen);
        for row in &rows {
            let outcome = fixture.choose(&row.target, None);
            assert_eq!(outcome, ChooseSymbolOutcome::Saved);
        }
        assert_eq!(fixture.list_symbols(), [None, None]);
    }

    #[test]
    fn a_picture_needs_something_it_belongs_to() {
        let fixture = founded();
        fixture.create_event("Swimming", EventVisibility::Shared);
        let target = fixture.list_rows(USUAL).remove(0).target;
        let unknown = "00000000000000000000000000000001";
        for (target, symbol) in [
            (target, "Not a name"),
            (SymbolTargetInput::Event(unknown.into()), "school"),
            (SymbolTargetInput::Routine(unknown.into()), "school"),
            (SymbolTargetInput::Event("?".into()), "school"),
            (SymbolTargetInput::Routine("?".into()), "school"),
        ] {
            let outcome = fixture.choose(&target, Some(symbol));
            assert_eq!(outcome, ChooseSymbolOutcome::Missing, "{target:?}");
        }
        assert_eq!(fixture.list_symbols(), [None]);
    }

    #[test]
    fn a_picture_that_cannot_be_saved_is_an_error() {
        let fixture = founded();
        fixture.create_event("Swimming", EventVisibility::Shared);
        let target = fixture.list_rows(USUAL).remove(0).target;
        // Files cannot be written where there is another file.
        let areas = fixture.device.folder.path().join("areas");
        fs::remove_dir_all(&areas).unwrap();
        fs::write(&areas, "").unwrap();
        let symbol = Some("school".into());
        let choice = SymbolChoice { target, symbol };
        assert!(fixture.week_plan.choose_symbol(choice).is_err());
    }
}
