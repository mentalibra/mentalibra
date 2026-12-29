//! What a day brings.

use jiff::civil::Date;

use crate::{
    event::{CalendarEntry, CalendarSubject},
    event_draft::EventVisibility,
    event_rules::EventRules,
    household::Timestamp,
    local_time::LocalTime,
    planned_reminders::{choose_offer_kind, find_end, is_open, to_timestamp},
    reminder::{
        OpenOffer, PrivateTime, ReminderItem, ReminderItemKind, ReminderSources, ReminderSubject,
    },
    task_occurrence::TaskOccurrence,
    time_zone_conversion::TimeZoneConversion,
};

/// One line of the summary.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SummaryItem {
    pub item: ReminderItem,
    pub subject: ReminderSubject,
}

/// Selects the same as the page of today: every event of the household, my
/// own tasks, what others ask me, and the tasks nobody has taken on.
#[derive(Debug)]
pub(crate) struct MorningSummary;

impl MorningSummary {
    /// When the summary of that day comes, also if the day may be empty: that
    /// can change until then.
    pub fn find_time(
        sources: &ReminderSources,
        day: Date,
        local_time: &LocalTime,
    ) -> Option<Timestamp> {
        let time = sources.preferences.morning_summary_at?;
        to_timestamp(day, time, &local_time.time_zone)
    }

    /// First what has a time, then the questions, last what nobody has taken on. Whatever is over
    /// by now is left out.
    pub fn list(sources: &ReminderSources, day: Date, local_time: &LocalTime) -> Vec<SummaryItem> {
        let mut items: Vec<_> = list_items(sources, day, local_time).collect();
        items.sort_by_key(|SummaryItem { item, .. }| {
            let rank = match item.kind {
                ReminderItemKind::UnassignedTask => 3,
                ReminderItemKind::Offer | ReminderItemKind::Request => 1,
                _ if item.time.is_some() => 0,
                _ => 2,
            };
            (rank, item.time.is_none(), item.time)
        });
        items
    }
}

fn list_items(
    sources: &ReminderSources,
    day: Date,
    local_time: &LocalTime,
) -> impl Iterator<Item = SummaryItem> {
    let events = sources.entries.iter();
    let tasks = sources.occurrences.iter();
    let private_times = sources.device.private_times.iter();
    events
        .filter_map(move |entry| create_event(entry, day, local_time))
        .chain(tasks.filter_map(move |occurrence| create_task(sources, occurrence, day)))
        .chain(private_times.filter_map(move |time| create_private(time, day, local_time)))
        .chain(sources.offers.iter().map(create_offer))
}

fn create_offer(offer: &OpenOffer) -> SummaryItem {
    SummaryItem {
        subject: ReminderSubject::Offer(offer.offer_id.to_bytes()),
        item: ReminderItem {
            kind: choose_offer_kind(offer),
            title: Some(offer.title.clone()),
            time: None,
            is_tomorrow: false,
            minutes_left: None,
        },
    }
}

fn create_event(entry: &CalendarEntry, day: Date, local_time: &LocalTime) -> Option<SummaryItem> {
    let CalendarSubject::Event(occurrence) = &entry.subject else {
        return None;
    };
    let is_shared = occurrence.entry.visibility == EventVisibility::Shared;
    // Holidays are worth a line on their first day only.
    let last_day = match EventRules::is_notice(entry) {
        true => entry.first_day,
        false => entry.last_day,
    };
    let is_that_day = entry.first_day <= day && day <= last_day;
    let is_over = find_end(entry, &local_time.time_zone)? <= local_time.now;
    let starts = entry.hours.filter(|_| entry.first_day == day);
    (is_shared && is_that_day && !is_over).then(|| SummaryItem {
        subject: ReminderSubject::Entry(occurrence.entry.event.event_id.to_bytes()),
        item: ReminderItem {
            kind: ReminderItemKind::Event,
            title: Some(occurrence.entry.event.title.clone()),
            time: starts.map(|hours| hours.start),
            is_tomorrow: false,
            minutes_left: None,
        },
    })
}

fn create_task(
    sources: &ReminderSources,
    occurrence: &TaskOccurrence,
    day: Date,
) -> Option<SummaryItem> {
    let due = occurrence.due.filter(|due| due.date <= day)?;
    let assignee = occurrence.assignee;
    let assignee = assignee.filter(|assignee| sources.member_ids.contains(assignee));
    // The question says it already.
    let task_id = Some(occurrence.entry.task.task_id);
    if assignee.is_none() && sources.offers.iter().any(|offer| offer.task_id == task_id) {
        return None;
    }
    let kind = match assignee {
        None => ReminderItemKind::UnassignedTask,
        Some(assignee) if assignee == sources.me => ReminderItemKind::Task,
        Some(_) => return None,
    };
    is_open(occurrence).then(|| SummaryItem {
        subject: ReminderSubject::Entry(occurrence.entry.task.task_id.to_bytes()),
        item: ReminderItem {
            kind,
            title: Some(occurrence.entry.task.title.clone()),
            time: due.time.filter(|_| due.date == day),
            is_tomorrow: false,
            minutes_left: None,
        },
    })
}

fn create_private(time: &PrivateTime, day: Date, local_time: &LocalTime) -> Option<SummaryItem> {
    // Its time says on which day it is here, wherever it was typed.
    let here = time
        .at
        .and_then(|at| TimeZoneConversion::to_datetime(at, &local_time.time_zone).ok());
    let date = here.map_or(time.date, |here| here.date());
    let is_over = time.ends.is_some_and(|ends| ends <= local_time.now);
    let (kind, counts) = match time.is_event {
        true => (ReminderItemKind::Event, date == day && !is_over),
        false => (ReminderItemKind::Task, date <= day),
    };
    counts.then_some(SummaryItem {
        subject: match time.is_event {
            true => ReminderSubject::PrivateEvent,
            false => ReminderSubject::PrivateTask,
        },
        item: ReminderItem {
            kind,
            title: None,
            time: None,
            is_tomorrow: false,
            minutes_left: None,
        },
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        event::EventSource,
        household::{FeedId, OfferId, TaskId},
        reminder::test_data::*,
    };

    fn describe(items: &[ReminderItem]) -> Vec<String> {
        let describe = |item: &ReminderItem| {
            let title = item.title.as_deref().unwrap_or("private");
            let time = item.time.map(|time| time.hour().to_string());
            format!("{:?} {title} {}", item.kind, time.unwrap_or_default())
        };
        items.iter().map(describe).collect()
    }

    fn list(sources: &ReminderSources, hour: i8) -> Vec<String> {
        let items = MorningSummary::list(sources, TODAY, &local(TODAY, hour, 0)).into_iter();
        let items: Vec<_> = items.map(|summed_up| summed_up.item).collect();
        describe(&items)
    }

    #[test]
    fn holidays_from_a_feed_are_named_once() {
        let yesterday = TODAY.yesterday().unwrap();
        let from_feed = |title, first_day, hours| {
            let mut entry = event(title, first_day, hours);
            entry.last_day = TOMORROW;
            with_event(entry, |entry| {
                entry.event.source = EventSource::Feed(FeedId::from_bytes([5; 16]));
            })
        };
        let sources = ReminderSources {
            entries: vec![
                from_feed("Old", yesterday, None),
                from_feed("New", TODAY, None),
                from_feed("Camp", yesterday, Some((clock(9, 0), clock(23, 0)))),
            ],
            ..usual()
        };
        assert_eq!(list(&sources, 7), ["Event New ", "Event Camp "]);
    }

    #[test]
    fn the_day_begins_with_what_has_a_time() {
        let yesterday = TODAY.yesterday().unwrap();
        let mut nobodys = task("Nobody", TODAY, Some(clock(8, 0)));
        nobodys.assignee = None;
        let mut left = task("Left", yesterday, None);
        left.assignee = Some(CHILD);
        let mut theirs = task("Theirs", TODAY, None);
        theirs.assignee = Some(PARTNER);
        let mut done = task("Done", TODAY, None);
        done.is_done = true;
        let mut ongoing = event("Ongoing", yesterday, Some((clock(9, 0), clock(23, 0))));
        ongoing.last_day = TOMORROW;
        let doctors = event("Doctor", TODAY, Some((clock(9, 0), clock(10, 0))));
        let doctors = with_event(doctors, |entry| {
            entry.event.person_ids.insert(PARTNER);
        });
        let mut busy = event("Busy", TODAY, None);
        busy.subject = CalendarSubject::Busy {
            member_id: PARTNER,
            label: None,
        };
        let mut sources = ReminderSources {
            occurrences: vec![
                nobodys,
                left,
                theirs,
                done,
                task("Old", yesterday, Some(clock(8, 0))),
                task("Call", TODAY, Some(clock(8, 0))),
                task("Later", TOMORROW, None),
            ],
            entries: vec![
                ongoing,
                doctors,
                busy,
                with_event(event("Private", TODAY, None), |entry| {
                    entry.visibility = EventVisibility::Private;
                }),
                event("Yesterday", yesterday, None),
                event("Tomorrow", TOMORROW, None),
            ],
            ..usual()
        };
        sources.device.private_times = vec![
            private_time(yesterday, None, true),
            private_time(yesterday, None, false),
            private_time(TODAY, Some(moment(TODAY, 9, 0)), true),
            private_time(TODAY, Some(moment(TODAY, 9, 0)), false),
            private_time(TOMORROW, None, true),
            private_time(TOMORROW, None, false),
        ];
        let expected = [
            "Task Call 8",
            "Event Doctor 9",
            "Event Ongoing ",
            "Task Old ",
            "Task private ",
            "Event private ",
            "Task private ",
            "UnassignedTask Nobody 8",
            "UnassignedTask Left ",
        ];
        assert_eq!(list(&sources, 7), expected);
        // What is over by then is left out.
        let later = list(&sources, 10);
        let gone = ["Event Doctor 9", "Event private "];
        let expected: Vec<_> = expected
            .into_iter()
            .filter(|line| !gone.contains(line))
            .collect();
        assert_eq!(later, expected);
    }

    #[test]
    fn a_question_is_named_once_and_after_what_has_a_time() {
        let mut open = task("Open", TODAY, None);
        open.assignee = None;
        let offer = |title: &str, task_id, is_request| OpenOffer {
            offer_id: OfferId::from_bytes([1; 16]),
            task_id,
            title: title.into(),
            is_request,
            is_urgent: false,
            due: None,
            follow_up_days: 3,
        };
        let task_id = Some(open.entry.task.task_id);
        let mut other = open.clone();
        other.entry.task.task_id = TaskId::from_bytes([9; 16]);
        other.entry.task.title = "Other".into();
        let mine = task("Mine", TODAY, None);
        let mine_id = Some(mine.entry.task.task_id);
        let sources = ReminderSources {
            occurrences: vec![open, other, mine, task("Call", TODAY, Some(clock(8, 0)))],
            offers: vec![
                offer("Open", task_id, false),
                offer("Mine", mine_id, true),
                offer("Shoes", None, false),
            ],
            ..usual()
        };
        let expected = [
            "Task Call 8",
            "Offer Open ",
            "Request Mine ",
            "Offer Shoes ",
            "Task Mine ",
            "UnassignedTask Other ",
        ];
        assert_eq!(list(&sources, 7), expected);
    }

    #[test]
    fn after_a_journey_something_private_is_on_the_day_it_has_here() {
        let mut sources = usual();
        sources.device.private_times = vec![
            private_time(TOMORROW, Some(moment(TODAY, 23, 0)), true),
            private_time(TOMORROW, Some(moment(TODAY, 23, 0)), false),
            private_time(TODAY, Some(moment(TOMORROW, 1, 0)), true),
            private_time(TODAY, Some(moment(TOMORROW, 1, 0)), false),
        ];
        assert_eq!(list(&sources, 7), ["Event private ", "Task private "]);
    }

    #[test]
    fn the_summary_comes_at_the_chosen_time() {
        let mut sources = usual();
        let now = local(TODAY, 5, 0);
        let find = |sources: &ReminderSources| MorningSummary::find_time(sources, TOMORROW, &now);
        assert_eq!(find(&sources), Some(moment(TOMORROW, 7, 0)));
        sources.preferences.morning_summary_at = None;
        assert_eq!(find(&sources), None);
    }
}
