//! What the calendar page can do.

use std::{collections::BTreeSet, path::Path};

use jiff::civil::Date;
use mentalibra_core::{
    calendar_entries::CalendarEntries,
    event::{Event, SeriesPlan},
    event_draft::{
        EventDraft, EventEdit, EventEditProblem, EventEntry, EventProblem, SeriesChange,
        SeriesEntries,
    },
    event_entries::EventEntries,
    event_factory::EventFactory,
    event_rules::EventRules,
    event_update::EventUpdate,
    household::{EventId, Timestamp},
    series_schedule::SeriesSchedule,
    series_update::SeriesUpdate,
    task_draft::EditStep,
    visibility::Visibility,
};
use mentalibra_store::{
    area_store::AreaStore, household_file_provider::HouseholdFileProvider, save_error::SaveError,
    secret_provider::SecretProvider,
};
use serde::Serialize;

use crate::{
    area_changes::AreaChanges,
    calendar_overview::{CalendarNames, CalendarOverview},
    clock_provider::ClockProvider,
    dialog::{
        CalendarPeriod, CalendarSummary, EventDayEditInput, EventDayKey, EventEditInput,
        EventInput, EventKey, EventSummary, SeriesRemoval,
    },
    household_events::{ChangeEventOutcome, EditEventOutcome, HouseholdEvents, SaveEventOutcome},
    household_feeds::HouseholdFeeds,
    household_persons::HouseholdPersons,
    session::Session,
    sync_notices::SyncNotices,
    sync_queue::SyncQueue,
};

/// How creating an event ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", content = "value")]
pub enum CreateEventOutcome {
    Saved,
    /// The event is saved, but the others do not see yet that I am busy.
    BlockMissing,
    Invalid(EventProblem),
    /// The page asks for the app PIN and tries again.
    PrivateAreaLocked,
}

/// How ending an event that comes back went.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", content = "value")]
pub enum DeleteRestOutcome {
    Deleted(SeriesRemoval),
    /// It is gone, or no longer as the page shows it.
    Missing,
    /// The page asks for the app PIN and tries again.
    PrivateAreaLocked,
}

/// Shows, creates, changes and deletes events.
#[derive(Debug)]
pub struct CalendarInteractors {
    session: Session,
    persons: HouseholdPersons,
    events: HouseholdEvents,
    feeds: HouseholdFeeds,
}

impl CalendarInteractors {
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
            events: HouseholdEvents::new(session.clone(), area_changes.clone()),
            feeds: HouseholdFeeds::new(session.clone(), area_changes),
            session,
        }
    }

    /// Removes what is left of events that were moved or saved only in part,
    /// as soon as the private area is open: until then the others see me busy.
    pub fn tidy_up(&self) {
        // If it fails, the calendar tries again.
        let _ = self.events.finish_moves();
    }

    /// # Panics
    /// If the household is locked.
    pub fn show_calendar(&self, period: CalendarPeriod) -> CalendarSummary {
        self.tidy_up();
        let local_time = ClockProvider::read_local_time();
        let date = period.date.unwrap_or(local_time.today);
        let days = CalendarOverview::find_days(period.view, date);
        let entries = CalendarEntries::list_between(
            self.events.list(),
            self.events.list_busy_blocks(),
            self.persons.find_own(),
            days,
            &local_time,
        );
        let persons = self.persons.list_names();
        let names = CalendarNames {
            persons: &persons,
            feeds: &self.feeds.list(),
        };
        CalendarSummary {
            view: period.view,
            date,
            today: local_time.today,
            days: CalendarOverview::build(days, entries, names),
            persons,
            is_private_area_open: self.session.is_private_area_open(),
            time_zone: local_time.time_zone,
        }
    }

    /// The events in the trash, the latest first.
    ///
    /// # Panics
    /// If the household is locked.
    pub fn show_deleted_events(&self) -> Vec<EventSummary> {
        // Only events of this app get there.
        let names = CalendarNames {
            persons: &self.persons.list_names(),
            feeds: &[],
        };
        CalendarOverview::list_deleted(self.events.list(), names)
    }

    /// # Panics
    /// If the household is locked.
    pub fn create_event(&self, input: EventInput) -> Result<CreateEventOutcome, SaveError> {
        let draft = EventDraft::from(input);
        if let Err(problem) = EventRules::check(&draft) {
            return Ok(CreateEventOutcome::Invalid(problem));
        }
        let created = EventFactory::create(
            draft,
            SecretProvider::draw_event_id(),
            SecretProvider::draw_busy_id(),
            &ClockProvider::read_local_time(),
        );
        let entry = match created {
            Ok(entry) => entry,
            Err(problem) => return Ok(CreateEventOutcome::Invalid(problem)),
        };
        Ok(match self.events.save(&entry, self.persons.find_own())? {
            SaveEventOutcome::Saved => CreateEventOutcome::Saved,
            SaveEventOutcome::BlockMissing => CreateEventOutcome::BlockMissing,
            SaveEventOutcome::PrivateAreaLocked => CreateEventOutcome::PrivateAreaLocked,
        })
    }

    /// Changes what was changed on the form, and nothing else, for all days
    /// of the event. It moves to the other area if others may see it from now
    /// on, or no longer.
    ///
    /// # Panics
    /// If the household is locked.
    pub fn edit_event(&self, input: EventEditInput) -> Result<EditEventOutcome, SaveError> {
        let EventEditInput { key, before, after } = input;
        let Some(event_id) = EventId::parse(&key.event_id) else {
            return Ok(EditEventOutcome::Missing);
        };
        let edit = EventEdit {
            before: before.into(),
            after: after.into(),
        };
        let visibilities = [edit.before.visibility, edit.after.visibility];
        let me = self.persons.find_own();
        self.events.edit(event_id, visibilities, me, |entries| {
            apply(
                &entries.section,
                entries.plan.clone(),
                &entries.further_sections,
                &edit,
            )
        })
    }

    /// Changes only this day of an event that comes back: it becomes an event
    /// of its own, and the series leaves the day out. What others may see of it
    /// is chosen for the whole series, so a change of that is refused.
    ///
    /// # Panics
    /// If the household is locked.
    pub fn edit_event_day(&self, input: EventDayEditInput) -> Result<EditEventOutcome, SaveError> {
        let EventDayEditInput { key, before, after } = input;
        // A single day has no rhythm.
        let single = |input: EventInput| EventInput {
            rhythm: None,
            ..input
        };
        let edit = EventEdit {
            before: single(before).into(),
            after: single(after).into(),
        };
        if shows_other(&edit) {
            return Ok(EditEventOutcome::Missing);
        }
        let now = ClockProvider::read_local_time().now;
        self.change_day(&key, |section, plan, replacement| {
            // Somebody else may have changed the same day meanwhile.
            let entry = replacement
                .or_else(|| SeriesUpdate::copy_day(&section, key.day, now))
                .ok_or(EventEditProblem::OutOfDate)?;
            let (entry, _) = apply(&entry, plan_of(&entry.event), &[], &edit)?;
            let plan = SeriesUpdate::exclude(plan, key.day);
            Ok((Some(entry), plan))
        })
    }

    /// Cancels only this day of an event that comes back.
    ///
    /// # Panics
    /// If the household is locked.
    pub fn delete_event_day(&self, key: &EventDayKey) -> Result<EditEventOutcome, SaveError> {
        self.change_whole_day(key, SeriesUpdate::exclude)
    }

    /// Brings a cancelled day back.
    ///
    /// # Panics
    /// If the household is locked.
    pub fn restore_event_day(&self, key: &EventDayKey) -> Result<EditEventOutcome, SaveError> {
        self.change_whole_day(key, SeriesUpdate::include)
    }

    /// Not if another event takes place instead by now: that one stays, and
    /// the day must not be there twice.
    fn change_whole_day(
        &self,
        key: &EventDayKey,
        change: impl FnOnce(SeriesPlan, Date) -> SeriesPlan,
    ) -> Result<EditEventOutcome, SaveError> {
        self.change_day(key, |_, plan, replacement| match replacement {
            Some(_) => Err(EventEditProblem::OutOfDate),
            None => Ok((None, change(plan, key.day))),
        })
    }

    /// `change` gets the section on its days, the plan, and the event that
    /// takes place instead of the day, unless that is in the trash.
    fn change_day(
        &self,
        key: &EventDayKey,
        change: impl FnOnce(
            EventEntry,
            SeriesPlan,
            Option<EventEntry>,
        ) -> Result<(Option<EventEntry>, SeriesPlan), EventEditProblem>,
    ) -> Result<EditEventOutcome, SaveError> {
        self.change_section(key, |section, entries| {
            if !EventRules::has_day(&section, key.day) {
                return Err(EventEditProblem::OutOfDate);
            }
            // Before the day is left out, only another member can have put an
            // event there.
            let is_left_out = section.event.excluded_days.contains(&key.day);
            let event_id = SeriesUpdate::find_replacement(&section.event, key.day);
            let replacement = EventEntries::find(entries.changed_days, event_id);
            let replacement =
                replacement.filter(|entry| is_left_out && entry.event.trashed_at.is_none());
            let (changed, plan) = change(section, entries.plan, replacement)?;
            let entries = changed.into_iter().chain([entries.section]);
            Ok(SeriesChange {
                entries: entries.collect(),
                plan,
            })
        })
    }

    /// Changes an event that comes back from this day on: another section
    /// goes on for the series, and this one ends the day before. As with a
    /// single day, what others may see of it stays.
    ///
    /// # Panics
    /// If the household is locked.
    pub fn edit_event_rest(&self, input: EventDayEditInput) -> Result<EditEventOutcome, SaveError> {
        let EventDayEditInput { key, before, after } = input;
        let edit = EventEdit {
            before: before.into(),
            after: after.into(),
        };
        if shows_other(&edit) {
            return Ok(EditEventOutcome::Missing);
        }
        let now = ClockProvider::read_local_time().now;
        self.change_section(&key, |section, entries| {
            if !EventRules::has_rest(&section, key.day) {
                return Err(EventEditProblem::OutOfDate);
            }
            let (rest, plan) = SeriesUpdate::split(&entries.section, entries.plan, key.day, now)
                .ok_or(EventEditProblem::OutOfDate)?;
            let (rest, plan) = apply(&rest, plan, &entries.further_sections, &edit)?;
            Ok(SeriesChange {
                entries: vec![rest, entries.section],
                plan,
            })
        })
    }

    /// Ends an event that comes back before this day.
    ///
    /// # Panics
    /// If the household is locked.
    pub fn delete_event_rest(&self, key: EventDayKey) -> Result<DeleteRestOutcome, SaveError> {
        let local_time = ClockProvider::read_local_time();
        let outcome = self.change_section(&key, |section, entries| {
            if EventRules::has_rest(&section, key.day) {
                Ok(SeriesUpdate::end(entries, key.day, &local_time))
            } else {
                Err(EventEditProblem::OutOfDate)
            }
        })?;
        Ok(match outcome {
            EditEventOutcome::Saved => DeleteRestOutcome::Deleted(SeriesRemoval {
                key,
                removed_at: local_time.now.unix_millis,
            }),
            EditEventOutcome::PrivateAreaLocked => DeleteRestOutcome::PrivateAreaLocked,
            EditEventOutcome::Missing | EditEventOutcome::Invalid(_) => DeleteRestOutcome::Missing,
        })
    }

    /// Lets it go on again, with the days that were deleted along with it.
    ///
    /// # Panics
    /// If the household is locked.
    pub fn restore_event_rest(
        &self,
        SeriesRemoval { key, removed_at }: &SeriesRemoval,
    ) -> Result<EditEventOutcome, SaveError> {
        let ended_at = Timestamp {
            unix_millis: *removed_at,
        };
        self.change_section(key, |section, entries| {
            let draw = SecretProvider::draw_busy_id;
            let resumed = SeriesUpdate::resume(entries, key.day, ended_at, draw);
            resumed
                .filter(|_| section.event.trashed_at.is_none() && EventRules::can_edit(&section))
                .ok_or(EventEditProblem::OutOfDate)
        })
    }

    /// `change` gets the event on the days that its series leaves it, and
    /// everything as it is stored.
    fn change_section(
        &self,
        EventDayKey { event, .. }: &EventDayKey,
        change: impl FnOnce(EventEntry, SeriesEntries) -> Result<SeriesChange, EventEditProblem>,
    ) -> Result<EditEventOutcome, SaveError> {
        let Some(event_id) = EventId::parse(&event.event_id) else {
            return Ok(EditEventOutcome::Missing);
        };
        let me = self.persons.find_own();
        self.events
            .change_series(event_id, area_of(event), me, |entries| {
                let section = SeriesSchedule::resolve(&entries.section, &entries.plan)
                    .ok_or(EventEditProblem::OutOfDate)?;
                change(section, entries)
            })
    }

    /// Moves an event with all of its days to the trash, also those that were
    /// changed on their own.
    ///
    /// # Panics
    /// If the household is locked.
    pub fn delete_event(&self, key: &EventKey) -> Result<ChangeEventOutcome, SaveError> {
        let local_time = ClockProvider::read_local_time();
        self.change_event(key, |entries| SeriesUpdate::trash(entries, &local_time))
    }

    /// Brings an event back from the trash, with the days that went there
    /// along with it.
    ///
    /// # Panics
    /// If the household is locked.
    pub fn restore_event(&self, key: &EventKey) -> Result<ChangeEventOutcome, SaveError> {
        self.change_event(key, |entries| {
            SeriesUpdate::restore(entries, SecretProvider::draw_busy_id)
        })
    }

    /// The page hands back what it was given. Anything else is no event.
    fn change_event(
        &self,
        key: &EventKey,
        change: impl FnOnce(SeriesEntries) -> SeriesChange,
    ) -> Result<ChangeEventOutcome, SaveError> {
        match EventId::parse(&key.event_id) {
            Some(event_id) => {
                let me = self.persons.find_own();
                self.events.change(event_id, area_of(key), me, change)
            }
            None => Ok(ChangeEventOutcome::Missing),
        }
    }
}

const fn area_of(key: &EventKey) -> Visibility {
    if key.is_private {
        Visibility::Private
    } else {
        Visibility::Shared
    }
}

/// Whether it changes what the others may see.
fn shows_other(EventEdit { before, after }: &EventEdit) -> bool {
    (before.visibility, before.busy_reason) != (after.visibility, after.busy_reason)
}

/// Of an event that no other one goes on for.
fn plan_of(event: &Event) -> SeriesPlan {
    SeriesPlan {
        event_id: event.event_id,
        split_days: BTreeSet::new(),
        excluded_days: event.excluded_days.clone(),
    }
}

/// The entry with what was changed on the form, and the plan that lets it go
/// on until the last date that was typed.
fn apply(
    entry: &EventEntry,
    plan: SeriesPlan,
    further_sections: &[EventEntry],
    edit: &EventEdit,
) -> Result<(EventEntry, SeriesPlan), EventEditProblem> {
    let shown = SeriesSchedule::resolve(entry, &plan).ok_or(EventEditProblem::OutOfDate)?;
    let current = EventInput::from(&shown).into();
    match EventRules::check_edit(&shown, edit, &current)? {
        EditStep::Apply => {
            let changed = EventUpdate::apply(entry.clone(), edit, SecretProvider::draw_busy_id())
                .map_err(EventEditProblem::Invalid)?;
            let last_date = |draft: &EventDraft| draft.rhythm.as_ref().map(|it| it.last_date);
            if last_date(&edit.before) == last_date(&edit.after) {
                return Ok((changed, plan));
            }
            let plan = SeriesUpdate::prolong(&changed.event, plan, further_sections)
                .map_err(EventEditProblem::Invalid)?;
            Ok((changed, plan))
        }
        // Its block may still be missing.
        EditStep::AlreadyDone => Ok((entry.clone(), plan)),
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use jiff::civil::{Date, date, time};
    use mentalibra_core::{
        event::{BusyCategory, BusyLabel, BusyReason, DateRange, EventTime},
        event_draft::EventVisibility,
    };

    use super::*;
    use crate::{
        dialog::{CalendarRowSubject, CalendarView, EventRhythmInput, RhythmInput, RhythmUnit},
        setup_interactors::test_data::*,
    };

    use EventVisibility::{BusyOnly, Private, Shared};

    struct Fixture {
        device: TestDevice,
        session: Session,
        calendar: CalendarInteractors,
    }

    /// A founded household, open in the session.
    fn founded() -> Fixture {
        let device = TestDevice::new();
        let session = Session::default();
        let mut app = device.launch_app(&session);
        app.create_household(&draft(), PIN).unwrap();
        let folder = device.folder.path();
        let notices = SyncNotices::default();
        let calendar = CalendarInteractors::new(folder, session.clone(), unheard_queue(), notices);
        Fixture {
            device,
            session,
            calendar,
        }
    }

    const DAY: Date = date(2027, 1, 5);

    fn input(title: &str, visibility: EventVisibility) -> EventInput {
        EventInput {
            title: title.into(),
            place: None,
            time: EventTime::AllDay {
                first_day: DAY,
                last_day: DAY,
            },
            rhythm: None,
            person_ids: Vec::new(),
            visibility,
            busy_reason: BusyReason::BusyOnly,
        }
    }

    fn weekly(input: EventInput) -> EventInput {
        EventInput {
            rhythm: Some(EventRhythmInput {
                rhythm: RhythmInput {
                    every: 1,
                    unit: RhythmUnit::Weeks,
                    weekdays: vec![2],
                },
                last_date: None,
            }),
            ..input
        }
    }

    impl Fixture {
        fn show(&self) -> CalendarSummary {
            self.calendar.show_calendar(CalendarPeriod {
                view: CalendarView::Month,
                date: Some(DAY),
            })
        }

        /// The events of the month, once for each day, and how many blocks.
        fn list(&self) -> (Vec<EventSummary>, usize) {
            let mut events = Vec::new();
            let mut blocks = 0;
            for row in self.show().days.into_iter().flat_map(|day| day.rows) {
                match row.subject {
                    CalendarRowSubject::Event(event) => events.push(*event),
                    CalendarRowSubject::Busy { is_me, .. } => {
                        assert!(is_me);
                        blocks += 1;
                    }
                }
            }
            (events, blocks)
        }

        fn create(&self, input: EventInput) -> CreateEventOutcome {
            self.calendar.create_event(input).unwrap()
        }

        fn edit(&self, event: &EventSummary, after: EventInput) -> EditEventOutcome {
            let edit = EventEditInput {
                key: event.key.clone(),
                before: event.draft.clone(),
                after,
            };
            self.calendar.edit_event(edit).unwrap()
        }

        /// What the others see of my days in this month.
        fn count_blocks(&self) -> usize {
            self.session.forget_private_area();
            self.list().1
        }
    }

    #[test]
    fn a_created_event_is_shown_with_everything_that_was_typed() {
        let fixture = founded();
        let me = fixture.show().persons.remove(0);
        let time_zone = fixture.show().time_zone;
        let typed = EventInput {
            place: Some(" Gym  ".into()),
            person_ids: vec![me.person_id.clone(), "nobody".into()],
            time: EventTime::Timed {
                start: DAY,
                start_time: time(15, 0, 0, 0),
                end: DAY,
                end_time: time(16, 0, 0, 0),
                time_zone,
            },
            ..weekly(input("  Gymnastics ", Shared))
        };
        let time = typed.time.clone();
        assert_eq!(fixture.create(typed.clone()), CreateEventOutcome::Saved);
        let summary = fixture.show();
        assert_eq!((summary.view, summary.date), (CalendarView::Month, DAY));
        assert!(summary.is_private_area_open);
        let (events, blocks) = fixture.list();
        assert_eq!((events.len(), blocks), (4, 0));
        let expected = EventInput {
            title: "Gymnastics".into(),
            place: Some("Gym".into()),
            person_ids: vec![me.person_id],
            ..typed
        };
        assert_eq!(events[0].draft, expected);
        assert_eq!(events[3].draft, expected);
        assert_eq!(events[0].time, time);
        assert_ne!(events[3].time, time);
        assert_eq!(events[0].person_names, [me.name]);
        assert!(events[0].is_recurring);
    }

    #[test]
    fn the_form_of_the_page_is_understood() {
        let typed = r#"{"title":"Gymnastics","place":null,"visibility":"BusyOnly",
            "busy_reason":{"kind":"Category","value":"Doctor"},
            "person_ids":[],"time":{"kind":"Timed","start":"2027-01-05","start_time":"15:00",
            "end":"2027-01-05","end_time":"16:00","time_zone":"Europe/Berlin"},
            "rhythm":{"rhythm":{"every":1,"unit":"Weeks","weekdays":[2]},"last_date":null}}"#;
        let typed: EventInput = serde_json::from_str(typed).unwrap();
        let expected = EventInput {
            time: EventTime::Timed {
                start: DAY,
                start_time: time(15, 0, 0, 0),
                end: DAY,
                end_time: time(16, 0, 0, 0),
                time_zone: "Europe/Berlin".into(),
            },
            busy_reason: BusyReason::Category(BusyCategory::Doctor),
            ..weekly(input("Gymnastics", BusyOnly))
        };
        assert_eq!(typed, expected);
    }

    #[test]
    fn the_others_see_only_what_they_are_to_see() {
        for (visibility, blocks) in [(Shared, 0), (BusyOnly, 1), (Private, 0)] {
            let fixture = founded();
            let saved = fixture.create(input("Present", visibility));
            assert_eq!(saved, CreateEventOutcome::Saved);
            assert_eq!((fixture.list().0.len(), fixture.list().1), (1, 0));
            assert_eq!(fixture.count_blocks(), blocks);
            assert_eq!(fixture.list().0.len(), usize::from(visibility == Shared));
        }
    }

    impl Fixture {
        /// What the family area says about why I am busy.
        fn list_labels(&self) -> Vec<Option<BusyLabel>> {
            let blocks = self.calendar.events.list_busy_blocks().into_iter();
            blocks.map(|block| block.label).collect()
        }
    }

    #[test]
    fn the_others_see_the_chosen_reason_and_every_later_one() {
        let doctor = BusyReason::Category(BusyCategory::Doctor);
        let with = |title: &str, visibility, busy_reason| EventInput {
            busy_reason,
            ..input(title, visibility)
        };
        let title = |title: &str| vec![Some(BusyLabel::Text(title.into()))];
        let fixture = founded();
        fixture.create(with("Teeth", BusyOnly, doctor));
        let expected = Some(BusyLabel::Category(BusyCategory::Doctor));
        assert_eq!(fixture.list_labels(), [expected]);
        for (after, labels) in [
            (with("Teeth", BusyOnly, BusyReason::Title), title("Teeth")),
            (with("Braces", BusyOnly, BusyReason::Title), title("Braces")),
            (with("Braces", BusyOnly, BusyReason::BusyOnly), vec![None]),
            (with("Teeth", Private, BusyReason::Title), vec![]),
            (with("Teeth", BusyOnly, BusyReason::BusyOnly), vec![None]),
            (with("Teeth", Shared, BusyReason::Title), vec![]),
        ] {
            let event = fixture.list().0.remove(0);
            let is_busy = after.visibility == BusyOnly;
            assert_eq!(fixture.edit(&event, after.clone()), EditEventOutcome::Saved);
            assert_eq!(fixture.list_labels(), labels);
            let shown = fixture.list().0.remove(0).draft.busy_reason;
            let expected = if is_busy {
                after.busy_reason
            } else {
                BusyReason::BusyOnly
            };
            assert_eq!(shown, expected);
        }
    }

    #[test]
    fn an_event_that_makes_no_sense_is_not_created() {
        let fixture = founded();
        let missing = CreateEventOutcome::Invalid(EventProblem::TitleMissing);
        assert_eq!(fixture.create(input(" ", Shared)), missing);
        let mut ended = weekly(input("Judo", Shared));
        ended.rhythm.as_mut().unwrap().last_date = Some(date(2027, 1, 4));
        let problem = CreateEventOutcome::Invalid(EventProblem::LastDateBeforeStart);
        assert_eq!(fixture.create(ended), problem);
        assert_eq!(fixture.list().0, []);
    }

    #[test]
    fn nothing_is_written_while_the_private_area_is_closed() {
        let fixture = founded();
        fixture.session.forget_private_area();
        for visibility in [BusyOnly, Private] {
            let locked = fixture.create(input("Present", visibility));
            assert_eq!(locked, CreateEventOutcome::PrivateAreaLocked);
        }
        assert_eq!(fixture.list(), (vec![], 0));
        assert_eq!(
            fixture.create(input("Judo", Shared)),
            CreateEventOutcome::Saved
        );
        let event = fixture.list().0.remove(0);
        let locked = fixture.edit(&event, input("Judo", BusyOnly));
        assert_eq!(locked, EditEventOutcome::PrivateAreaLocked);
        assert_eq!(fixture.list(), (vec![event], 0));
    }

    #[test]
    fn every_edit_leaves_one_event_and_at_most_one_block() {
        for from in [Shared, BusyOnly, Private] {
            for to in [Shared, BusyOnly, Private] {
                let fixture = founded();
                fixture.create(input("Judo", from));
                let event = fixture.list().0.remove(0);
                let after = weekly(input("Karate", to));
                assert_eq!(fixture.edit(&event, after.clone()), EditEventOutcome::Saved);
                let (events, blocks) = fixture.list();
                assert_eq!((events.len(), blocks), (4, 0));
                assert_eq!(events[0].draft, after);
                // And back again, to a single day.
                let expected = if to == BusyOnly { 4 } else { 0 };
                let back = fixture.edit(&events[1], input("Judo", from));
                assert_eq!(back, EditEventOutcome::Saved);
                assert_eq!(fixture.list().0[0].draft, input("Judo", from));
                assert_eq!(fixture.count_blocks(), usize::from(from == BusyOnly));
                let fixture = founded();
                fixture.create(input("Judo", from));
                let event = fixture.list().0.remove(0);
                fixture.edit(&event, after);
                assert_eq!(fixture.count_blocks(), expected);
            }
        }
    }

    #[test]
    fn an_event_that_is_not_as_it_was_shown_is_not_edited() {
        let fixture = founded();
        fixture.create(input("Judo", Private));
        let event = fixture.list().0.remove(0);
        fixture.edit(&event, input("Doctor", Private));
        let outdated = fixture.edit(&event, input("Judo", Shared));
        assert_eq!(outdated, EditEventOutcome::Missing);
        let invalid = fixture.edit(&event, input("", Private));
        let missing = EditEventOutcome::Invalid(EventProblem::TitleMissing);
        assert_eq!(invalid, missing);
        let unknown = EventSummary {
            key: EventKey {
                event_id: "nothing".into(),
                is_private: true,
            },
            ..event
        };
        let nowhere = fixture.edit(&unknown, input("Judo", Private));
        assert_eq!(nowhere, EditEventOutcome::Missing);
        assert_eq!(fixture.list().0[0].draft.title, "Doctor");
    }

    #[test]
    fn a_deleted_event_comes_back_with_all_of_its_days() {
        for visibility in [Shared, BusyOnly, Private] {
            let fixture = founded();
            fixture.create(weekly(input("Judo", visibility)));
            let (events, _) = fixture.list();
            let key = &events[2].key;
            let deleted = fixture.calendar.delete_event(key).unwrap();
            assert_eq!(deleted, ChangeEventOutcome::Saved);
            assert_eq!(fixture.list(), (vec![], 0));
            let trash = fixture.calendar.show_deleted_events();
            assert_eq!((trash.len(), &trash[0].key), (1, key));
            let restored = fixture.calendar.restore_event(key).unwrap();
            assert_eq!(restored, ChangeEventOutcome::Saved);
            assert_eq!(fixture.list(), (events, 0));
            assert_eq!(fixture.calendar.show_deleted_events(), []);
            let blocks = if visibility == BusyOnly { 4 } else { 0 };
            assert_eq!(fixture.count_blocks(), blocks);
        }
    }

    #[test]
    fn a_deleted_event_has_no_block() {
        let fixture = founded();
        fixture.create(input("Judo", BusyOnly));
        let key = fixture.list().0.remove(0).key;
        fixture.calendar.delete_event(&key).unwrap();
        assert_eq!(fixture.count_blocks(), 0);
        // Not while it is closed, and nothing that is none.
        for key in [
            key,
            EventKey {
                event_id: "x".into(),
                is_private: false,
            },
        ] {
            let missing = ChangeEventOutcome::Missing;
            assert_eq!(fixture.calendar.delete_event(&key).unwrap(), missing);
            assert_eq!(fixture.calendar.restore_event(&key).unwrap(), missing);
        }
    }

    #[test]
    fn the_calendar_begins_with_today() {
        let fixture = founded();
        let summary = fixture.calendar.show_calendar(CalendarPeriod {
            view: CalendarView::Week,
            date: None,
        });
        assert_eq!(summary.date, summary.today);
        assert_eq!(summary.days.len(), 7);
        assert!(summary.days.iter().any(|day| day.date == summary.today));
    }

    #[test]
    fn a_block_left_behind_goes_without_a_look_at_the_calendar() {
        let fixture = founded();
        fixture.create(input("Judo", BusyOnly));
        let event = fixture.list().0.remove(0);
        // The family area cannot be saved while the event becomes private.
        let folder = fixture.device.folder.path();
        let family = fixture.session.read_locked_keyring().family_key.area_id;
        let file = folder.join("areas").join(format!("{family}.area"));
        fs::rename(&file, folder.join("aside")).unwrap();
        fs::create_dir_all(file.join("in the way")).unwrap();
        let edit = EventEditInput {
            key: event.key,
            before: event.draft,
            after: input("Judo", Private),
        };
        assert!(fixture.calendar.edit_event(edit).is_err());
        fs::remove_dir_all(&file).unwrap();
        fs::rename(folder.join("aside"), &file).unwrap();
        let count = || fixture.calendar.events.list_busy_blocks().len();
        assert_eq!(count(), 1);
        fixture.calendar.tidy_up();
        assert_eq!(count(), 0);
    }

    /// The third of four Tuesdays.
    const THIRD: Date = date(2027, 1, 19);

    fn on(day: Date, input: EventInput) -> EventInput {
        EventInput {
            time: EventTime::AllDay {
                first_day: day,
                last_day: day,
            },
            rhythm: None,
            ..input
        }
    }

    fn day_key(event: &EventSummary, day: Date) -> EventDayKey {
        EventDayKey {
            event: event.key.clone(),
            day,
        }
    }

    impl Fixture {
        /// A series on four days of the month.
        fn create_series(&self, visibility: EventVisibility) -> EventSummary {
            self.create(weekly(input("Judo", visibility)));
            self.list().0.remove(0)
        }

        fn edit_third(&self, event: &EventSummary, after: EventInput) -> EditEventOutcome {
            let edit = EventDayEditInput {
                key: day_key(event, THIRD),
                before: on(THIRD, event.draft.clone()),
                after,
            };
            self.calendar.edit_event_day(edit).unwrap()
        }

        fn delete_third(&self, event: &EventSummary) -> EditEventOutcome {
            let key = day_key(event, THIRD);
            self.calendar.delete_event_day(&key).unwrap()
        }

        fn restore_third(&self, event: &EventSummary) -> EditEventOutcome {
            let key = day_key(event, THIRD);
            self.calendar.restore_event_day(&key).unwrap()
        }

        /// First day and title of everything in the month.
        fn list_titles(&self) -> Vec<(Date, String)> {
            let events = self.list().0.into_iter();
            let titles = events.map(|event| match event.time {
                EventTime::AllDay { first_day, .. } => (first_day, event.draft.title),
                EventTime::Timed { start, .. } => (start, event.draft.title),
            });
            titles.collect()
        }
    }

    fn judo_on(days: &[i8]) -> Vec<(Date, String)> {
        let days = days.iter();
        days.map(|day| (date(2027, 1, *day), "Judo".into()))
            .collect()
    }

    #[test]
    fn only_one_day_of_a_series_is_changed() {
        for visibility in [Shared, BusyOnly, Private] {
            let fixture = founded();
            let series = fixture.create_series(visibility);
            let moved = on(date(2027, 1, 20), input("Karate", visibility));
            let saved = fixture.edit_third(&series, moved.clone());
            assert_eq!(saved, EditEventOutcome::Saved);
            let mut expected = judo_on(&[5, 12, 20, 26]);
            expected[2].1 = "Karate".into();
            assert_eq!(fixture.list_titles(), expected);
            let events = fixture.list().0;
            assert_eq!(events[2].draft, moved);
            assert!(!events[2].is_recurring);
            assert_eq!(events[0].draft, series.draft);
            let blocks = if visibility == BusyOnly { 4 } else { 0 };
            assert_eq!(fixture.count_blocks(), blocks);
        }
    }

    #[test]
    fn a_cancelled_day_comes_back_and_nothing_else_changes() {
        for visibility in [Shared, BusyOnly, Private] {
            let fixture = founded();
            let series = fixture.create_series(visibility);
            let before = fixture.list();
            // Trying again after a failure is no mistake.
            for _ in 0..2 {
                assert_eq!(fixture.delete_third(&series), EditEventOutcome::Saved);
                assert_eq!(fixture.list_titles(), judo_on(&[5, 12, 26]));
            }
            assert_eq!(fixture.calendar.show_deleted_events(), []);
            assert_eq!(fixture.restore_third(&series), EditEventOutcome::Saved);
            assert_eq!(fixture.list(), before);
            fixture.delete_third(&series);
            let blocks = if visibility == BusyOnly { 3 } else { 0 };
            assert_eq!(fixture.count_blocks(), blocks);
        }
    }

    #[test]
    fn whoever_changes_a_changed_day_once_more_changes_the_same_event() {
        let fixture = founded();
        let series = fixture.create_series(Shared);
        fixture.edit_third(&series, on(THIRD, input("Karate", Shared)));
        // Another page still shows the day as it was.
        let with_place = EventInput {
            place: Some("Gym".into()),
            ..on(THIRD, input("Judo", Shared))
        };
        let saved = fixture.edit_third(&series, with_place);
        assert_eq!(saved, EditEventOutcome::Saved);
        let events = fixture.list().0;
        assert_eq!(events.len(), 4);
        assert_eq!(events[2].draft.title, "Karate");
        assert_eq!(events[2].draft.place.as_deref(), Some("Gym"));
        // It can neither be cancelled nor brought back from there.
        assert_eq!(fixture.delete_third(&series), EditEventOutcome::Missing);
        assert_eq!(fixture.restore_third(&series), EditEventOutcome::Missing);
        assert_eq!(fixture.list().0, events);
        // Once it is deleted, the day may come back and be changed again.
        fixture.calendar.delete_event(&events[2].key).unwrap();
        assert_eq!(fixture.list_titles(), judo_on(&[5, 12, 26]));
        assert_eq!(fixture.restore_third(&series), EditEventOutcome::Saved);
        fixture.edit_third(&series, on(THIRD, input("Yoga", Shared)));
        assert_eq!(fixture.list_titles()[2], (THIRD, "Yoga".into()));
        assert_eq!(fixture.calendar.show_deleted_events(), []);
    }

    #[test]
    fn a_day_is_changed_only_as_it_was_shown() {
        let fixture = founded();
        let series = fixture.create_series(Shared);
        let before = fixture.list();
        let refuse = |after| fixture.edit_third(&series, after);
        let title_missing = EditEventOutcome::Invalid(EventProblem::TitleMissing);
        assert_eq!(refuse(on(THIRD, input("", Shared))), title_missing);
        // Who sees it is chosen for the whole series.
        for visibility in [BusyOnly, Private] {
            let hidden = refuse(on(THIRD, input("Judo", visibility)));
            assert_eq!(hidden, EditEventOutcome::Missing);
        }
        let mut unknown = series.clone();
        unknown.key.event_id = "nothing".into();
        assert_eq!(fixture.delete_third(&unknown), EditEventOutcome::Missing);
        let wednesday = day_key(&series, date(2027, 1, 20));
        let deleted = fixture.calendar.delete_event_day(&wednesday).unwrap();
        assert_eq!(deleted, EditEventOutcome::Missing);
        assert_eq!(fixture.list(), before);
        // Meanwhile somebody moved the series to another weekday.
        let mut moved = on(date(2027, 1, 6), series.draft.clone());
        moved.rhythm = weekly(moved.clone()).rhythm;
        moved.rhythm.as_mut().unwrap().rhythm.weekdays = vec![3];
        assert_eq!(fixture.edit(&series, moved), EditEventOutcome::Saved);
        let late = refuse(on(THIRD, input("Karate", Shared)));
        assert_eq!(late, EditEventOutcome::Missing);
        assert_eq!(fixture.delete_third(&series), EditEventOutcome::Missing);
    }

    #[test]
    fn what_others_see_of_a_private_day_stays_as_the_series_says() {
        let fixture = founded();
        let series = fixture.create_series(BusyOnly);
        let before = fixture.list();
        let mut with_title = input("Judo", BusyOnly);
        with_title.busy_reason = BusyReason::Title;
        for changed in [input("Judo", Private), input("Judo", Shared), with_title] {
            let refused = fixture.edit_third(&series, on(THIRD, changed));
            assert_eq!(refused, EditEventOutcome::Missing);
        }
        assert_eq!(fixture.list(), before);
        let karate = on(THIRD, input("Karate", BusyOnly));
        let saved = fixture.edit_third(&series, karate);
        assert_eq!(saved, EditEventOutcome::Saved);
    }

    #[test]
    fn a_day_of_a_private_series_waits_for_the_pin() {
        let fixture = founded();
        let series = fixture.create_series(BusyOnly);
        fixture.session.forget_private_area();
        let locked = EditEventOutcome::PrivateAreaLocked;
        let karate = on(THIRD, input("Karate", BusyOnly));
        assert_eq!(fixture.edit_third(&series, karate), locked);
        assert_eq!(fixture.delete_third(&series), locked);
        assert_eq!(fixture.restore_third(&series), locked);
        assert_eq!(fixture.list().1, 4);
    }

    #[test]
    fn a_changed_day_has_no_rhythm_whatever_the_page_sends() {
        let fixture = founded();
        let series = fixture.create_series(Shared);
        let with_rhythm = weekly(on(THIRD, input("Karate", Shared)));
        let saved = fixture.edit_third(&series, with_rhythm);
        assert_eq!(saved, EditEventOutcome::Saved);
        assert_eq!(fixture.list().0.len(), 4);
    }

    /// Another member knows the series from when it was shared, and puts an
    /// event where one of its days would go.
    #[test]
    fn another_member_cannot_get_in_the_way_of_a_private_day() {
        let fixture = founded();
        let series = fixture.create_series(Shared);
        let private = EventInput {
            visibility: Private,
            ..series.draft.clone()
        };
        assert_eq!(fixture.edit(&series, private), EditEventOutcome::Saved);
        let series = fixture.list().0.remove(0);
        let mut forged = fixture.calendar.events.list().remove(0);
        forged.visibility = Shared;
        forged.event.event_id = SeriesUpdate::find_replacement(&forged.event, THIRD);
        forged.event.title = "Forged".into();
        forged.event.recurrence = None;
        let me = fixture.calendar.persons.find_own();
        fixture.calendar.events.save(&forged, me).unwrap();
        let karate = on(THIRD, input("Karate", Private));
        assert_eq!(fixture.edit_third(&series, karate), EditEventOutcome::Saved);
        let titles = fixture.list_titles();
        assert_eq!(titles[2], (THIRD, "Karate".into()));
        assert!(titles.iter().all(|(_, title)| title != "Forged"));
    }

    const SECOND: Date = date(2027, 1, 12);
    const LAST: Date = date(2027, 1, 26);
    const EACH: [EventVisibility; 3] = [Shared, BusyOnly, Private];

    impl Fixture {
        /// The event as the calendar shows it on this day.
        fn on_day(&self, day: Date) -> EventSummary {
            let events = self.list().0.into_iter();
            let mut events = events.filter(|event| start_of(&event.time) == day);
            let event = events.next().unwrap();
            assert_eq!(events.next(), None);
            event
        }

        /// What the form sends for this day and all that follow.
        fn edit_rest(
            &self,
            event: &EventSummary,
            day: Date,
            change: impl FnOnce(&mut EventInput),
        ) -> EditEventOutcome {
            let before = EventInput {
                time: on(day, event.draft.clone()).time,
                ..event.draft.clone()
            };
            let mut after = before.clone();
            change(&mut after);
            let key = day_key(event, day);
            let input = EventDayEditInput { key, before, after };
            self.calendar.edit_event_rest(input).unwrap()
        }

        fn rename_rest(&self, day: Date, title: &str) {
            let event = self.on_day(day);
            let saved = self.edit_rest(&event, day, |after| after.title = title.into());
            assert_eq!(saved, EditEventOutcome::Saved);
        }

        fn delete_rest(&self, day: Date) -> SeriesRemoval {
            let key = day_key(&self.on_day(day), day);
            match self.calendar.delete_event_rest(key).unwrap() {
                DeleteRestOutcome::Deleted(removal) => removal,
                refused => panic!("{refused:?}"),
            }
        }

        fn change_only(&self, day: Date, title: &str) {
            let event = self.on_day(day);
            let edit = EventDayEditInput {
                key: day_key(&event, day),
                before: on(day, event.draft.clone()),
                after: on(day, input(title, event.draft.visibility)),
            };
            let saved = self.calendar.edit_event_day(edit).unwrap();
            assert_eq!(saved, EditEventOutcome::Saved);
        }

        fn list_names(&self) -> Vec<String> {
            let titles = self.list_titles().into_iter();
            titles.map(|(_, title)| title).collect()
        }

        /// The days on which the others see me busy, whatever I see.
        fn list_busy_days(&self) -> Vec<Date> {
            let blocks = self.calendar.events.list_busy_blocks();
            let days = CalendarOverview::find_days(CalendarView::Month, DAY);
            let nobody = mentalibra_core::household::MemberId::from_bytes([9; 16]);
            let local_time = ClockProvider::read_local_time();
            let entries =
                CalendarEntries::list_between(Vec::new(), blocks, nobody, days, &local_time);
            let mut days: Vec<_> = entries.iter().map(|entry| entry.first_day).collect();
            days.sort_unstable();
            days
        }

        fn assert_blocks(&self, visibility: EventVisibility, days: &[Date]) {
            let days = if visibility == BusyOnly { days } else { &[] };
            assert_eq!(self.list_busy_days(), days);
        }
    }

    fn start_of(time: &EventTime) -> Date {
        match time {
            EventTime::AllDay { first_day, .. } => *first_day,
            EventTime::Timed { start, .. } => *start,
        }
    }

    #[test]
    fn a_series_goes_on_in_another_way_from_a_day_on() {
        for visibility in EACH {
            for last_date in [None, Some(LAST)] {
                for (day, expected) in [
                    (SECOND, ["Judo", "Karate", "Karate", "Karate"]),
                    (THIRD, ["Judo", "Judo", "Karate", "Karate"]),
                    (LAST, ["Judo", "Judo", "Judo", "Karate"]),
                ] {
                    let fixture = founded();
                    let mut series = weekly(input("Judo", visibility));
                    series.rhythm.as_mut().unwrap().last_date = last_date;
                    fixture.create(series);
                    fixture.rename_rest(day, "Karate");
                    assert_eq!(fixture.list_names(), expected);
                    let (before, after) = (fixture.on_day(DAY), fixture.on_day(day));
                    let ends = |event: &EventSummary| event.draft.rhythm.clone().unwrap().last_date;
                    assert_eq!(ends(&before), day.yesterday().ok());
                    assert_eq!(ends(&after), last_date);
                    assert_eq!(start_of(&after.draft.time), day);
                    fixture.assert_blocks(visibility, &[DAY, SECOND, THIRD, LAST]);
                }
            }
        }
    }

    #[test]
    fn a_series_goes_on_from_its_own_days_only() {
        let fixture = founded();
        let series = fixture.create_series(BusyOnly);
        let wednesday = date(2027, 1, 13);
        let refuse = |day, change: fn(&mut EventInput)| fixture.edit_rest(&series, day, change);
        for day in [DAY, wednesday, date(2026, 12, 29)] {
            assert_eq!(
                refuse(day, |after| after.title = "Karate".into()),
                EditEventOutcome::Missing
            );
            let deleted = fixture.calendar.delete_event_rest(day_key(&series, day));
            assert_eq!(deleted.unwrap(), DeleteRestOutcome::Missing);
        }
        for change in [
            (|after| after.visibility = Private) as fn(&mut EventInput),
            |after| after.visibility = Shared,
            |after| after.busy_reason = BusyReason::Title,
        ] {
            assert_eq!(refuse(THIRD, change), EditEventOutcome::Missing);
        }
        let untitled = EditEventOutcome::Invalid(EventProblem::TitleMissing);
        assert_eq!(refuse(THIRD, |after| after.title.clear()), untitled);
        fixture.delete_third(&series);
        assert_eq!(
            refuse(THIRD, |after| after.title = "Karate".into()),
            EditEventOutcome::Missing
        );
        assert_eq!(fixture.list_names(), ["Judo"; 3]);
        fixture.session.forget_private_area();
        let locked = refuse(LAST, |after| after.title = "Karate".into());
        assert_eq!(locked, EditEventOutcome::PrivateAreaLocked);
        let deleted = fixture.calendar.delete_event_rest(day_key(&series, LAST));
        assert_eq!(deleted.unwrap(), DeleteRestOutcome::PrivateAreaLocked);
    }

    #[test]
    fn a_rest_can_move_to_another_weekday_and_come_less_often() {
        let fixture = founded();
        let series = fixture.create_series(BusyOnly);
        let saved = fixture.edit_rest(&series, SECOND, |after| {
            after.time = on(date(2027, 1, 14), after.clone()).time;
            let rhythm = &mut after.rhythm.as_mut().unwrap().rhythm;
            (rhythm.every, rhythm.weekdays) = (2, vec![4]);
        });
        assert_eq!(saved, EditEventOutcome::Saved);
        let days = [DAY, date(2027, 1, 14), date(2027, 1, 28)];
        assert_eq!(fixture.list_busy_days(), days);
    }

    #[test]
    fn days_changed_on_their_own_stay_when_the_rest_changes() {
        for visibility in EACH {
            let fixture = founded();
            fixture.create_series(visibility);
            fixture.change_only(SECOND, "Exam");
            fixture.change_only(LAST, "Party");
            fixture.rename_rest(THIRD, "Karate");
            let expected = ["Judo", "Exam", "Karate", "Party"];
            assert_eq!(fixture.list_names(), expected);
            // The day still belongs to the series it was changed in.
            let karate = fixture.on_day(THIRD);
            let busy = fixture.calendar.delete_event_day(&day_key(&karate, LAST));
            assert_eq!(busy.unwrap(), EditEventOutcome::Missing);
            fixture.assert_blocks(visibility, &[DAY, SECOND, THIRD, LAST]);
        }
    }

    #[test]
    fn a_series_can_be_split_again_before_and_after() {
        for visibility in EACH {
            for days in [[SECOND, LAST], [LAST, SECOND]] {
                let fixture = founded();
                fixture.create_series(visibility);
                for day in days {
                    fixture.rename_rest(day, &format!("From {day}"));
                }
                let middle = "From 2027-01-12";
                let expected = ["Judo", middle, middle, "From 2027-01-26"];
                assert_eq!(fixture.list_names(), expected);
                // One day of a later section is left out and comes back.
                let third = fixture.on_day(THIRD);
                assert_eq!(fixture.delete_third(&third), EditEventOutcome::Saved);
                fixture.assert_blocks(visibility, &[DAY, SECOND, LAST]);
                assert_eq!(fixture.restore_third(&third), EditEventOutcome::Saved);
                fixture.change_only(THIRD, "Exam");
                assert_eq!(fixture.list_names()[2], "Exam");
                fixture.assert_blocks(visibility, &[DAY, SECOND, THIRD, LAST]);
            }
        }
    }

    #[test]
    fn a_series_ends_with_its_changed_days_and_goes_on_again() {
        for visibility in EACH {
            let fixture = founded();
            fixture.create_series(visibility);
            fixture.change_only(SECOND, "Exam");
            fixture.change_only(LAST, "Party");
            let before = fixture.list();
            let removal = fixture.delete_rest(THIRD);
            assert_eq!(fixture.list_names(), ["Judo", "Exam"]);
            fixture.assert_blocks(visibility, &[DAY, SECOND]);
            let restore = |removal| fixture.calendar.restore_event_rest(removal).unwrap();
            let other = SeriesRemoval {
                key: day_key(&fixture.on_day(DAY), LAST),
                ..removal.clone()
            };
            assert_eq!(restore(&other), EditEventOutcome::Missing);
            assert_eq!(restore(&removal), EditEventOutcome::Saved);
            assert_eq!(fixture.list(), before);
            fixture.assert_blocks(visibility, &[DAY, SECOND, THIRD, LAST]);
            assert_eq!(restore(&removal), EditEventOutcome::Missing);
        }
    }

    #[test]
    fn a_changed_day_deleted_earlier_does_not_come_back_with_the_rest() {
        let fixture = founded();
        fixture.create_series(Shared);
        fixture.change_only(LAST, "Party");
        let party = fixture.on_day(LAST);
        fixture.calendar.delete_event(&party.key).unwrap();
        let removal = SeriesRemoval {
            removed_at: 0,
            ..fixture.delete_rest(THIRD)
        };
        fixture.calendar.restore_event_rest(&removal).unwrap();
        assert_eq!(fixture.list_names(), ["Judo"; 3]);
    }

    #[test]
    fn a_series_in_the_trash_does_not_go_on_again() {
        let fixture = founded();
        fixture.create_series(Shared);
        let removal = fixture.delete_rest(THIRD);
        let key = fixture.on_day(DAY).key;
        fixture.calendar.delete_event(&key).unwrap();
        let outcome = fixture.calendar.restore_event_rest(&removal).unwrap();
        assert_eq!(outcome, EditEventOutcome::Missing);
    }

    #[test]
    fn a_whole_section_goes_to_the_trash_with_its_changed_days_and_back() {
        for visibility in EACH {
            let fixture = founded();
            fixture.create_series(visibility);
            fixture.change_only(SECOND, "Exam");
            fixture.change_only(LAST, "Party");
            fixture.rename_rest(THIRD, "Karate");
            let all = fixture.list();
            for (day, left, busy) in [
                (DAY, ["Karate", "Party"], [THIRD, LAST]),
                (THIRD, ["Judo", "Exam"], [DAY, SECOND]),
            ] {
                let key = fixture.on_day(day).key;
                fixture.calendar.delete_event(&key).unwrap();
                assert_eq!(fixture.list_names(), left);
                fixture.assert_blocks(visibility, &busy);
                assert_eq!(fixture.calendar.show_deleted_events().len(), 2);
                fixture.calendar.restore_event(&key).unwrap();
                assert_eq!(fixture.list(), all);
                fixture.assert_blocks(visibility, &[DAY, SECOND, THIRD, LAST]);
            }
        }
    }

    impl Fixture {
        fn prolong(&self, day: Date, last_date: Option<Date>) -> EditEventOutcome {
            let event = self.on_day(day);
            let mut after = event.draft.clone();
            after.rhythm.as_mut().unwrap().last_date = last_date;
            self.edit(&event, after)
        }
    }

    #[test]
    fn a_series_that_ended_can_be_prolonged_until_another_one_goes_on() {
        for visibility in EACH {
            let fixture = founded();
            fixture.create_series(visibility);
            fixture.rename_rest(LAST, "Karate");
            fixture.delete_rest(SECOND);
            assert_eq!(fixture.list_names(), ["Judo", "Karate"]);
            let goes_on = EditEventOutcome::Invalid(EventProblem::SeriesGoesOn);
            assert_eq!(fixture.prolong(DAY, None), goes_on);
            assert_eq!(fixture.prolong(DAY, Some(LAST)), goes_on);
            assert_eq!(fixture.list_names(), ["Judo", "Karate"]);
            let saved = fixture.prolong(DAY, LAST.yesterday().ok());
            assert_eq!(saved, EditEventOutcome::Saved);
            assert_eq!(fixture.list_names(), ["Judo", "Judo", "Judo", "Karate"]);
            // Once the other one is in the trash, nothing is in the way.
            let karate = fixture.on_day(LAST).key;
            fixture.calendar.delete_event(&karate).unwrap();
            assert_eq!(fixture.prolong(DAY, None), EditEventOutcome::Saved);
            assert_eq!(fixture.list_names(), ["Judo"; 4]);
            // It takes its days again.
            fixture.calendar.restore_event(&karate).unwrap();
            assert_eq!(fixture.list_names(), ["Judo", "Judo", "Judo", "Karate"]);
            fixture.assert_blocks(visibility, &[DAY, SECOND, THIRD, LAST]);
        }
    }

    #[test]
    fn a_change_of_the_hours_does_not_let_an_ended_series_go_on() {
        let fixture = founded();
        fixture.create_series(BusyOnly);
        fixture.delete_rest(THIRD);
        let event = fixture.on_day(DAY);
        let mut after = event.draft.clone();
        after.time = EventTime::AllDay {
            first_day: DAY,
            last_day: DAY.tomorrow().unwrap(),
        };
        assert_eq!(fixture.edit(&event, after), EditEventOutcome::Saved);
        assert_eq!(fixture.list_busy_days(), [DAY, SECOND]);
    }

    #[test]
    fn a_section_that_changes_the_area_leaves_the_others_as_they_are() {
        for (from, to) in [(Shared, BusyOnly), (BusyOnly, Shared), (Private, Shared)] {
            for moved in [DAY, THIRD] {
                let fixture = founded();
                fixture.create_series(from);
                fixture.rename_rest(SECOND, "Karate");
                fixture.rename_rest(LAST, "Yoga");
                let third = fixture.on_day(THIRD);
                fixture.delete_third(&third);
                let names = ["Judo", "Karate", "Yoga"];
                assert_eq!(fixture.list_names(), names);
                let moved = fixture.on_day(if moved == DAY { DAY } else { SECOND });
                let after = EventInput {
                    visibility: to,
                    ..moved.draft.clone()
                };
                assert_eq!(fixture.edit(&moved, after), EditEventOutcome::Saved);
                assert_eq!(fixture.list_names(), names);
                let family = fixture.session.read_open_household().into_family_area();
                let keys = automerge::ReadDoc::keys(&family.document.document, automerge::ROOT);
                let keys: Vec<_> = keys.collect();
                // Nothing in the family area tells of the private ones.
                let shared: Vec<_> = fixture.list().0;
                let shared = shared.iter().filter(|event| !event.key.is_private);
                let shared: Vec<_> = shared.map(|event| event.key.event_id.clone()).collect();
                for key in keys.iter().filter(|key| key.starts_with("event:")) {
                    assert!(shared.iter().any(|id| key.contains(id)), "{key}");
                    let is_link = key.ends_with(":continues");
                    assert!(from == Shared || !is_link, "{key}");
                }
            }
        }
    }

    #[test]
    fn what_comes_back_on_the_last_of_the_month_still_does_after_a_split() {
        let fixture = founded();
        let mut rent = weekly(on(date(2027, 1, 31), input("Rent", Shared)));
        rent.rhythm = weekly(rent.clone()).rhythm;
        let rhythm = &mut rent.rhythm.as_mut().unwrap().rhythm;
        (rhythm.unit, rhythm.weekdays) = (RhythmUnit::Months, vec![]);
        fixture.create(rent);
        let rent = fixture.list().0.remove(0);
        let day = date(2027, 2, 28);
        let saved = fixture.edit_rest(&rent, day, |after| after.title = "New".into());
        assert_eq!(saved, EditEventOutcome::Saved);
        let mut events = fixture.calendar.events.list();
        events.retain(|entry| entry.event.continues.is_some());
        let days = DateRange {
            first_day: date(2027, 1, 1),
            last_day: date(2027, 5, 1),
        };
        let nobody = fixture.calendar.persons.find_own();
        let local_time = ClockProvider::read_local_time();
        let entries = CalendarEntries::list_between(events, vec![], nobody, days, &local_time);
        let days: Vec<_> = entries.iter().map(|entry| entry.first_day).collect();
        assert_eq!(days, [day, date(2027, 3, 31), date(2027, 4, 30)]);
    }
}
