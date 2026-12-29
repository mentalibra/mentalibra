//! What the calendar page can do.

use std::path::Path;

use jiff::civil::Date;
use mentalibra_core::{
    calendar_entries::CalendarEntries,
    event::SeriesLink,
    event_draft::{EventDraft, EventEdit, EventEditProblem, EventEntry, EventProblem},
    event_factory::EventFactory,
    event_rules::EventRules,
    event_update::EventUpdate,
    household::EventId,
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
        EventInput, EventKey, EventSummary,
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
        self.events
            .edit(event_id, visibilities, me, |entry| apply(entry, &edit))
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
        let shown = |draft: &EventDraft| (draft.visibility, draft.busy_reason);
        if shown(&edit.before) != shown(&edit.after) {
            return Ok(EditEventOutcome::Missing);
        }
        let now = ClockProvider::read_local_time().now;
        self.change_day(&key, |series, replacement| {
            // Somebody else may have changed the same day meanwhile.
            let entry = replacement
                .or_else(|| SeriesUpdate::copy_day(&series, key.day, now))
                .ok_or(EventEditProblem::OutOfDate)?;
            let entry = apply(entry, &edit)?;
            Ok(vec![entry, SeriesUpdate::exclude(series, key.day)])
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
        change: impl FnOnce(EventEntry, Date) -> EventEntry,
    ) -> Result<EditEventOutcome, SaveError> {
        self.change_day(key, |series, replacement| match replacement {
            Some(_) => Err(EventEditProblem::OutOfDate),
            None => Ok(vec![change(series, key.day)]),
        })
    }

    /// `change` gets the series and the event that takes place instead of the
    /// day, unless that is in the trash.
    fn change_day(
        &self,
        EventDayKey { event, day }: &EventDayKey,
        change: impl FnOnce(EventEntry, Option<EventEntry>) -> Result<Vec<EventEntry>, EventEditProblem>,
    ) -> Result<EditEventOutcome, SaveError> {
        let Some(event_id) = EventId::parse(&event.event_id) else {
            return Ok(EditEventOutcome::Missing);
        };
        let series = SeriesLink {
            event_id,
            day: *day,
        };
        let me = self.persons.find_own();
        self.events
            .change_day(series, area_of(event), me, |series, replacement| {
                if !EventRules::has_day(&series, *day) {
                    return Err(EventEditProblem::OutOfDate);
                }
                // Before the day is left out, only another member can have put
                // an event there.
                let is_left_out = series.event.excluded_days.contains(day);
                let replacement =
                    replacement.filter(|entry| is_left_out && entry.event.trashed_at.is_none());
                change(series, replacement)
            })
    }

    /// Moves an event with all of its days to the trash.
    ///
    /// # Panics
    /// If the household is locked.
    pub fn delete_event(&self, key: &EventKey) -> Result<ChangeEventOutcome, SaveError> {
        let local_time = ClockProvider::read_local_time();
        self.change_event(key, |entry| EventUpdate::trash(entry, &local_time))
    }

    /// Brings an event back from the trash.
    ///
    /// # Panics
    /// If the household is locked.
    pub fn restore_event(&self, key: &EventKey) -> Result<ChangeEventOutcome, SaveError> {
        let busy_id = SecretProvider::draw_busy_id();
        self.change_event(key, |entry| EventUpdate::restore(entry, busy_id))
    }

    /// The page hands back what it was given. Anything else is no event.
    fn change_event(
        &self,
        key: &EventKey,
        change: impl FnOnce(EventEntry) -> EventEntry,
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

fn apply(entry: EventEntry, edit: &EventEdit) -> Result<EventEntry, EventEditProblem> {
    let current = EventInput::from(&entry).into();
    match EventRules::check_edit(&entry, edit, &current)? {
        EditStep::Apply => EventUpdate::apply(entry, edit, SecretProvider::draw_busy_id())
            .map_err(EventEditProblem::Invalid),
        // Its block may still be missing.
        EditStep::AlreadyDone => Ok(entry),
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use jiff::civil::{Date, date, time};
    use mentalibra_core::{
        event::{BusyCategory, BusyLabel, BusyReason, EventTime},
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
        let link = SeriesLink {
            event_id: EventId::parse(&series.key.event_id).unwrap(),
            day: THIRD,
        };
        let mut forged = fixture.calendar.events.list().remove(0);
        forged.visibility = Shared;
        forged.event.event_id = SeriesUpdate::find_replacement(link);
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
}
