//! What the page of today shows.

use jiff::ToSpan;
use mentalibra_core::{
    event::{CalendarEntry, CalendarSubject, DateRange},
    event_rules::EventRules,
    feed::Feed,
    follow_up::{FollowUp, FollowUpKind},
    local_time::LocalTime,
    run::RoutineDay,
    run_rules::RunRules,
    scheduled_items::ScheduledItems,
    task_occurrence::TaskOccurrence,
};

use crate::{
    calendar_overview::{CalendarNames, CalendarOverview},
    dialog::{CalendarRow, ResponsibilityRow, TaskFilter, TaskGroup, TaskRow, TodaySummary},
    member_names::MemberNames,
    task_overview::TaskOverview,
};

/// Selects what matters today.
#[derive(Debug)]
pub(crate) struct TodayOverview;

impl TodayOverview {
    pub fn build(
        items: ScheduledItems,
        names: MemberNames<'_>,
        feeds: &[Feed],
        offers: Vec<ResponsibilityRow>,
        local_time: &LocalTime,
    ) -> TodaySummary {
        let ScheduledItems {
            occurrences,
            entries,
            routines,
            follow_ups,
            is_private_area_open,
            ..
        } = items;
        let persons = names.persons;
        let task_offers = TaskOverview::list_offers(&occurrences, names, local_time);
        let waiting = select_waiting(&follow_ups, &occurrences, local_time);
        let follow_ups = TaskOverview::build(TaskFilter::Mine, waiting, names, local_time);
        let mine = TaskOverview::build(TaskFilter::Mine, occurrences.clone(), names, local_time);
        let all = TaskOverview::build(TaskFilter::All, occurrences, names, local_time);
        let (due_today, others): (Vec<_>, Vec<_>) = mine
            .into_iter()
            .partition(|row| row.group == TaskGroup::Today);
        let calendar_names = CalendarNames { persons, feeds };
        TodaySummary {
            date: local_time.today,
            routines: routines
                .into_iter()
                .filter(|day| RunRules::matters(&day.progress, local_time.now))
                .map(|day| {
                    let RoutineDay { planned, progress } = day;
                    (&planned.routine, planned.day, progress, local_time).into()
                })
                .collect(),
            offers,
            first_event_tomorrow: find_first_tomorrow(&entries, calendar_names, local_time),
            events: list_rows(entries, calendar_names, local_time),
            due_today,
            still_open: others
                .into_iter()
                .filter(|row| row.group == TaskGroup::StillOpen && !has_task(&follow_ups, row))
                .collect(),
            unassigned: all
                .into_iter()
                .filter(|row| is_unassigned(row) && !has_task(&task_offers, row))
                .collect(),
            task_offers,
            follow_ups,
            persons: persons.to_vec(),
            is_private_area_open,
        }
    }
}

/// Then it is there already, with a question.
fn has_task(asked: &[TaskRow], row: &TaskRow) -> bool {
    asked.iter().any(|asked| asked.task_id == row.task_id)
}

/// The tasks that have waited so long that I am asked whether somebody should
/// relieve me. The question stays until I react.
fn select_waiting(
    follow_ups: &[FollowUp],
    occurrences: &[TaskOccurrence],
    local_time: &LocalTime,
) -> Vec<TaskOccurrence> {
    let is_waiting = |occurrence: &&TaskOccurrence| {
        follow_ups.iter().any(|step| {
            step.task_id == occurrence.entry.task.task_id
                && step.at <= local_time.now
                && step.kind != FollowUpKind::RemindAgain
        })
    };
    occurrences.iter().filter(is_waiting).cloned().collect()
}

/// Whoever left the household takes care of nothing any more.
fn is_unassigned(row: &TaskRow) -> bool {
    let is_due = matches!(row.group, TaskGroup::StillOpen | TaskGroup::Today);
    is_due && row.assignee_name.is_none() && !row.is_private
}

fn list_rows(
    mut entries: Vec<CalendarEntry>,
    names: CalendarNames<'_>,
    local_time: &LocalTime,
) -> Vec<CalendarRow> {
    let today = DateRange {
        first_day: local_time.today,
        last_day: local_time.today,
    };
    // Holidays are named once, not for weeks.
    entries.retain(|entry| entry.first_day == today.first_day || !EventRules::is_notice(entry));
    let days = CalendarOverview::build(today, entries, names);
    days.into_iter().flat_map(|day| day.rows).collect()
}

/// Only what begins then: the rest is among the events of today. Holidays
/// would hide what there is to do.
fn find_first_tomorrow(
    entries: &[CalendarEntry],
    names: CalendarNames<'_>,
    local_time: &LocalTime,
) -> Option<CalendarRow> {
    let tomorrow = local_time.today.checked_add(1.day()).ok()?;
    let begins = |entry: &&CalendarEntry| {
        entry.first_day == tomorrow
            && matches!(entry.subject, CalendarSubject::Event(_))
            && !EventRules::is_notice(entry)
    };
    let days = DateRange {
        first_day: tomorrow,
        last_day: tomorrow,
    };
    let entries = entries.iter().filter(begins).cloned().collect();
    let days = CalendarOverview::build(days, entries, names);
    days.into_iter().flat_map(|day| day.rows).next()
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use jiff::civil::{Date, date, time};
    use mentalibra_core::{
        event::{BusyReason, EventTime},
        event_draft::EventVisibility,
        household::{MemberId, OfferId, Timestamp},
        private_times::PrivateTimes,
        reminder::{DeviceReminders, NotificationChannel, ReminderSources, USUAL_PREFERENCES},
        reminder_history::ReminderHistory,
        reminder_schedule::ReminderSchedule,
        task_draft::AssignmentScope,
        task_offer::TaskOffer,
        visibility::Visibility,
    };

    use mentalibra_core::membership::Membership;

    use super::*;
    use crate::{
        calendar_interactors::CalendarInteractors,
        dialog::{CalendarRowSubject, DueInput, EventInput, PersonName, TaskInput},
        household_schedule::HouseholdSchedule,
        session::Session,
        setup_interactors::test_data::*,
        sync_notices::SyncNotices,
        task_interactors::TaskInteractors,
    };

    /// A Wednesday.
    const TODAY: Date = date(2027, 1, 6);
    const YESTERDAY: Date = date(2027, 1, 5);
    const TOMORROW: Date = date(2027, 1, 7);

    struct Fixture {
        _device: TestDevice,
        session: Session,
        tasks: TaskInteractors,
        calendar: CalendarInteractors,
        persons: Vec<PersonName>,
    }

    /// A founded household, open in the session.
    fn founded() -> Fixture {
        let device = TestDevice::new();
        let session = Session::default();
        let mut app = device.launch_app(&session);
        app.create_household(&draft(), PIN).unwrap();
        let folder: &Path = device.folder.path();
        let (queue, notices) = (unheard_queue, SyncNotices::default);
        let tasks = TaskInteractors::new(folder, session.clone(), queue(), notices());
        Fixture {
            calendar: CalendarInteractors::new(folder, session.clone(), queue(), notices()),
            persons: tasks.show_tasks(TaskFilter::All).persons,
            tasks,
            session,
            _device: device,
        }
    }

    /// Everybody with these names, and the first one is me.
    fn membership(persons: &[PersonName]) -> Membership {
        let ids = persons.iter().map(|person| &person.person_id);
        let ids: Vec<_> = ids.map(|id| MemberId::parse(id).unwrap()).collect();
        Membership {
            me: ids[0],
            member_ids: ids.iter().copied().collect(),
            reachable_ids: ids.into_iter().collect(),
        }
    }

    fn build(items: ScheduledItems, persons: &[PersonName], today: Date) -> TodaySummary {
        let names = MemberNames {
            persons,
            membership: &membership(persons),
        };
        TodayOverview::build(items, names, &[], Vec::new(), &local_time(today))
    }

    fn local_time(today: Date) -> LocalTime {
        LocalTime {
            now: Timestamp { unix_millis: 0 },
            today,
            time_zone: "Europe/Berlin".into(),
        }
    }

    impl Fixture {
        fn me(&self) -> MemberId {
            MemberId::parse(&self.persons[0].person_id).unwrap()
        }

        fn list(&self, today: Date) -> ScheduledItems {
            let open = self.session.read_open_household();
            HouseholdSchedule::list(open, &membership(&self.persons), &local_time(today))
        }

        fn show(&self, today: Date) -> TodaySummary {
            build(self.list(today), &self.persons, today)
        }

        fn add_task(&self, title: &str, is_mine: bool, due: Option<Date>, visibility: Visibility) {
            let due = due.map(|date| DueInput {
                date,
                time: None,
                rhythm: None,
            });
            let input = TaskInput {
                question: None,
                next_steps: Vec::new(),
                notes: String::new(),
                responsibility_id: None,
                title: title.into(),
                visibility,
                assignee: is_mine.then(|| self.persons[0].person_id.clone()),
                person_ids: Vec::new(),
                due,
            };
            self.tasks.create_task(input).unwrap();
        }

        fn add_event(
            &self,
            title: &str,
            first: (Date, i8),
            last: (Date, i8),
            who: EventVisibility,
        ) {
            let input = EventInput {
                title: title.into(),
                place: None,
                time: EventTime::Timed {
                    start: first.0,
                    start_time: time(first.1, 0, 0, 0),
                    end: last.0,
                    end_time: time(last.1, 0, 0, 0),
                    time_zone: "Europe/Berlin".into(),
                },
                rhythm: None,
                person_ids: Vec::new(),
                visibility: who,
                busy_reason: BusyReason::BusyOnly,
            };
            self.calendar.create_event(input).unwrap();
        }
    }

    fn titles(rows: &[TaskRow]) -> Vec<&str> {
        rows.iter().map(|row| row.title.as_str()).collect()
    }

    fn subjects<'a>(rows: impl IntoIterator<Item = &'a CalendarRow>) -> Vec<String> {
        rows.into_iter()
            .map(|row| match &row.subject {
                CalendarRowSubject::Event(event) => event.draft.title.clone(),
                CalendarRowSubject::Busy { name, .. } => format!("busy {}", name.as_ref().unwrap()),
            })
            .collect()
    }

    #[test]
    fn a_day_without_anything_is_empty() {
        let fixture = founded();
        fixture.add_task("Some day", true, None, Visibility::Shared);
        fixture.add_task("Some day too", false, None, Visibility::Shared);
        let expected = TodaySummary {
            task_offers: Vec::new(),
            follow_ups: Vec::new(),
            routines: Vec::new(),
            offers: Vec::new(),
            date: TODAY,
            events: Vec::new(),
            due_today: Vec::new(),
            still_open: Vec::new(),
            unassigned: Vec::new(),
            first_event_tomorrow: None,
            persons: fixture.persons.clone(),
            is_private_area_open: true,
        };
        assert_eq!(fixture.show(TODAY), expected);
    }

    #[test]
    fn my_tasks_and_those_of_nobody_show_once_they_are_due() {
        let fixture = founded();
        for (date, day) in [(YESTERDAY, "before"), (TODAY, "today"), (TOMORROW, "after")] {
            for is_mine in [true, false] {
                let title = format!("{day} {is_mine}");
                fixture.add_task(&title, is_mine, Some(date), Visibility::Shared);
            }
        }
        fixture.add_task("private", true, Some(TODAY), Visibility::Private);
        let today = fixture.show(TODAY);
        assert_eq!(titles(&today.due_today), ["today true", "private"]);
        assert_eq!(titles(&today.still_open), ["before true"]);
        assert_eq!(titles(&today.unassigned), ["before false", "today false"]);
        // Midnight has passed.
        let tomorrow = fixture.show(TOMORROW);
        assert_eq!(titles(&tomorrow.due_today), ["after true"]);
        assert_eq!(tomorrow.still_open.len(), 3);
        assert_eq!(tomorrow.unassigned.len(), 3);
    }

    #[test]
    fn what_somebody_else_takes_care_of_does_not_show() {
        let fixture = founded();
        fixture.add_task("Shoes", true, Some(TODAY), Visibility::Shared);
        let mut persons = fixture.persons.clone();
        let robin = MemberId::from_bytes([7; 16]);
        persons.push(PersonName {
            person_id: robin.to_string(),
            name: "Robin".into(),
            is_member: true,
            is_me: false,
        });
        let show = |assignee, persons: &[PersonName]| {
            let mut items = fixture.list(TODAY);
            // Only this time, for example.
            items.occurrences[0].assignee = assignee;
            let today = build(items, persons, TODAY);
            (today.due_today.len(), today.unassigned.len())
        };
        assert_eq!(show(Some(fixture.me()), &persons), (1, 0));
        assert_eq!(show(Some(robin), &persons), (0, 0));
        // Whoever left takes care of nothing any more.
        assert_eq!(show(Some(robin), &fixture.persons), (0, 1));
        let mut items = fixture.list(TODAY);
        items.occurrences[0].assignee = None;
        items.occurrences[0].entry.visibility = Visibility::Private;
        // Only shared tasks can be taken on.
        let today = build(items, &persons, TODAY);
        assert_eq!(today.unassigned, []);
    }

    #[test]
    fn a_question_about_an_open_task_stands_for_it() {
        let fixture = founded();
        fixture.add_task("Shoes", false, Some(TODAY), Visibility::Shared);
        fixture.add_task("Socks", false, Some(TODAY), Visibility::Shared);
        let mut persons = fixture.persons.clone();
        let robin = MemberId::from_bytes([7; 16]);
        persons.push(PersonName {
            person_id: robin.to_string(),
            name: "Robin".into(),
            is_member: true,
            is_me: false,
        });
        let mut items = fixture.list(TODAY);
        let shoes = items.occurrences.iter_mut();
        let mut shoes = shoes.filter(|occurrence| occurrence.entry.task.title == "Shoes");
        shoes.next().unwrap().entry.task.offers = vec![TaskOffer {
            offer_id: OfferId::from_bytes([9; 16]),
            assignment_id: None,
            number: 1,
            scope: AssignmentScope::FromNowOn,
            from: None,
            to: fixture.me(),
            proposed_by: robin,
            note: String::new(),
            is_urgent: false,
            offered_at: Timestamp { unix_millis: 1 },
            declined: None,
        }];
        let today = build(items, &persons, TODAY);
        assert_eq!(titles(&today.task_offers), ["Shoes"]);
        assert_eq!(titles(&today.unassigned), ["Socks"]);
    }

    #[test]
    fn events_of_today_show_and_the_first_one_that_begins_tomorrow() {
        use EventVisibility::Shared;
        let fixture = founded();
        fixture.add_event("Fair", (YESTERDAY, 9), (TOMORROW, 18), Shared);
        fixture.add_event("School", (TODAY, 19), (TODAY, 20), Shared);
        fixture.add_event("Doctor", (TODAY, 9), (TODAY, 10), Shared);
        fixture.add_event("Late", (TOMORROW, 15), (TOMORROW, 16), Shared);
        fixture.add_event("Early", (TOMORROW, 8), (TOMORROW, 9), Shared);
        let today = fixture.show(TODAY);
        assert_eq!(subjects(&today.events), ["Fair", "Doctor", "School"]);
        assert_eq!(subjects(&today.first_event_tomorrow), ["Early"]);
        // Nothing begins on the day after.
        assert_eq!(fixture.show(TOMORROW).first_event_tomorrow, None);
        let last = fixture.show(Date::MAX);
        assert_eq!((last.events, last.first_event_tomorrow), (vec![], None));
    }

    #[test]
    fn a_locked_private_area_keeps_everything_to_itself() {
        let fixture = founded();
        let me = fixture.persons[0].name.clone();
        fixture.add_task("Present", true, Some(TODAY), Visibility::Private);
        let day = ((TODAY, 9), (TODAY, 10));
        let next = ((TOMORROW, 9), (TOMORROW, 10));
        fixture.add_event("Secret", day.0, day.1, EventVisibility::Private);
        fixture.add_event("Exam", day.0, day.1, EventVisibility::BusyOnly);
        fixture.add_event("Trip", next.0, next.1, EventVisibility::BusyOnly);
        let open = fixture.show(TODAY);
        assert!(open.is_private_area_open);
        assert_eq!(subjects(&open.events), ["Exam", "Secret"]);
        assert_eq!(subjects(&open.first_event_tomorrow), ["Trip"]);
        assert_eq!(titles(&open.due_today), ["Present"]);

        fixture.session.forget_private_area();
        let locked = fixture.show(TODAY);
        assert!(!locked.is_private_area_open);
        assert_eq!(subjects(&locked.events), [format!("busy {me}")]);
        // That somebody is busy is no event to look forward to.
        assert_eq!(locked.first_event_tomorrow, None);
        assert_eq!(locked.due_today, []);
    }

    /// Both say what the day brings, so they must not contradict each other.
    #[test]
    fn the_morning_summary_has_the_same_as_the_page() {
        let fixture = founded();
        for (date, day) in [(YESTERDAY, "before"), (TODAY, "today"), (TOMORROW, "after")] {
            fixture.add_task(day, true, Some(date), Visibility::Shared);
            fixture.add_task(
                &format!("open {day}"),
                false,
                Some(date),
                Visibility::Shared,
            );
            fixture.add_task(&format!("own {day}"), true, Some(date), Visibility::Private);
            let hours = ((date, 9), (date, 10));
            fixture.add_event(
                &format!("event {day}"),
                hours.0,
                hours.1,
                EventVisibility::Shared,
            );
            fixture.add_event("Secret", hours.0, hours.1, EventVisibility::Private);
        }
        fixture.add_task("Some day", true, None, Visibility::Shared);
        fixture.add_event(
            "Fair",
            (YESTERDAY, 9),
            (TOMORROW, 18),
            EventVisibility::Shared,
        );
        let page = fixture.show(TODAY);
        let rows = [page.due_today, page.still_open, page.unassigned].concat();
        let tasks = rows.iter().map(|row| (row.title.clone(), row.is_private));
        let events = page.events.iter().map(|row| match &row.subject {
            CalendarRowSubject::Event(event) => (event.draft.title.clone(), event.key.is_private),
            CalendarRowSubject::Busy { .. } => panic!("nobody else is there"),
        });
        // Something private has no title there.
        let mut expected: Vec<_> = tasks
            .chain(events)
            .map(|(title, is_private)| (!is_private).then_some(title))
            .collect();
        expected.sort();

        let seven = |date: Date| Timestamp {
            unix_millis: date
                .at(7, 0, 0, 0)
                .in_tz("Europe/Berlin")
                .unwrap()
                .timestamp()
                .as_millisecond(),
        };
        let now = LocalTime {
            now: seven(TODAY),
            ..local_time(TODAY)
        };
        let items = fixture.list(TODAY);
        let sources = ReminderSources {
            offers: Vec::new(),
            follow_ups: Vec::new(),
            routines: Vec::new(),
            reminding_feeds: std::collections::BTreeSet::new(),
            me: fixture.me(),
            member_ids: [fixture.me()].into(),
            preferences: USUAL_PREFERENCES,
            device: DeviceReminders {
                private_times: PrivateTimes::list(&items, &std::collections::BTreeSet::new(), &now)
                    .unwrap(),
                ..ReminderHistory::begin(seven(YESTERDAY))
            },
            occurrences: items.occurrences,
            entries: items.entries,
        };
        let due = ReminderSchedule::list_due(&sources, &now);
        assert_eq!(due.len(), 1);
        assert_eq!(due[0].channel, NotificationChannel::MorningSummary);
        let items = due[0].items.iter();
        let mut titles: Vec<_> = items.map(|item| item.title.clone()).collect();
        titles.sort();
        assert_eq!(titles, expected);
    }

    #[test]
    fn holidays_show_on_their_first_day_only() {
        let fixture = founded();
        let feed_id = mentalibra_core::household::FeedId::from_bytes([5; 16]);
        let holidays = |first_day, last_day| {
            fixture.add_event(
                "Doctor",
                (first_day, 9),
                (first_day, 10),
                EventVisibility::Shared,
            );
            let mut items = fixture.list(TODAY);
            let mut holidays = items.entries.pop().unwrap();
            let CalendarSubject::Event(occurrence) = &mut holidays.subject else {
                panic!("an event");
            };
            occurrence.entry.event.source = mentalibra_core::event::EventSource::Feed(feed_id);
            holidays.first_day = first_day;
            holidays.last_day = last_day;
            holidays.hours = None;
            items.entries = vec![holidays];
            build(items, &fixture.persons, TODAY)
        };
        let first = holidays(TODAY, TOMORROW);
        assert!(first.events[0].is_notice);
        assert_eq!(holidays(YESTERDAY, TOMORROW).events, []);
        assert_eq!(holidays(TOMORROW, TOMORROW).first_event_tomorrow, None);
    }
}
