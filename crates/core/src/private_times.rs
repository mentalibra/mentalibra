//! What reminders may know about private entries.

use std::collections::BTreeSet;

use jiff::{ToSpan, civil::Date};

use crate::{
    event::{CalendarEntry, CalendarSubject, EventSource},
    event_draft::EventVisibility,
    household::FeedId,
    local_time::LocalTime,
    planned_reminders::{find_end, to_timestamp},
    reminder::PrivateTime,
    scheduled_items::ScheduledItems,
    visibility::Visibility,
};

/// Reduces private entries to when they are.
#[derive(Debug)]
pub struct PrivateTimes;

impl PrivateTimes {
    /// `None` if the private area is closed. What lasts several days is there
    /// for each of them from today on, the first time with its hours.
    ///
    /// Events of a feed that is not in `reminding_feeds` have no hours: they
    /// are only part of the day.
    pub fn list(
        items: &ScheduledItems,
        reminding_feeds: &BTreeSet<FeedId>,
        local_time: &LocalTime,
    ) -> Option<Vec<PrivateTime>> {
        if !items.is_private_area_open {
            return None;
        }
        let tasks = items.occurrences.iter().filter(|occurrence| {
            let task = &occurrence.entry;
            task.visibility == Visibility::Private
                && task.task.trashed_at.is_none()
                && !occurrence.is_done
        });
        let tasks = tasks
            .filter_map(|occurrence| occurrence.due)
            .map(|due| PrivateTime {
                date: due.date,
                at: due
                    .time
                    .and_then(|time| to_timestamp(due.date, time, &local_time.time_zone)),
                ends: None,
                is_event: false,
            });
        let events = items.entries.iter().filter(|entry| is_private(entry));
        let events = events.flat_map(|entry| {
            let is_wanted = is_reminding(entry, reminding_feeds);
            let days = list_days(entry, local_time).into_iter();
            days.map(move |time| PrivateTime {
                at: time.at.filter(|_| is_wanted),
                ..time
            })
        });
        Some(tasks.chain(events).collect())
    }
}

fn is_private(entry: &CalendarEntry) -> bool {
    match &entry.subject {
        CalendarSubject::Event(occurrence) => {
            occurrence.entry.visibility != EventVisibility::Shared
        }
        CalendarSubject::Busy { .. } => false,
    }
}

fn is_reminding(entry: &CalendarEntry, reminding_feeds: &BTreeSet<FeedId>) -> bool {
    let CalendarSubject::Event(occurrence) = &entry.subject else {
        return false;
    };
    match occurrence.entry.event.source {
        EventSource::Feed(feed_id) => reminding_feeds.contains(&feed_id),
        EventSource::Mentalibra | EventSource::Unknown => true,
    }
}

fn list_days(entry: &CalendarEntry, local_time: &LocalTime) -> Vec<PrivateTime> {
    let begins = entry
        .hours
        .and_then(|hours| to_timestamp(entry.first_day, hours.start, &local_time.time_zone));
    let ends = begins.and_then(|_| find_end(entry, &local_time.time_zone));
    let first = entry.first_day.max(local_time.today);
    // As far as rhythms are worked out.
    let last = entry
        .last_day
        .min(local_time.today.saturating_add(33.days()));
    let days = first.series(1.day()).take_while(|day: &Date| *day <= last);
    days.map(|date| PrivateTime {
        date,
        at: begins.filter(|_| date == first),
        ends: ends.filter(|_| date == first),
        is_event: true,
    })
    .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{feed::test_data::FEED_ID, reminder::test_data::*};

    fn list(items: &ScheduledItems) -> Option<Vec<PrivateTime>> {
        PrivateTimes::list(items, &[FEED_ID].into(), &local(TODAY, 12, 0))
    }

    fn items() -> ScheduledItems {
        ScheduledItems {
            offers: Vec::new(),
            follow_ups: Vec::new(),
            routines: Vec::new(),
            occurrences: Vec::new(),
            entries: Vec::new(),
            is_private_area_open: true,
        }
    }

    #[test]
    fn a_closed_area_is_not_an_empty_one() {
        assert_eq!(list(&items()), Some(Vec::new()));
        let closed = ScheduledItems {
            is_private_area_open: false,
            ..items()
        };
        assert_eq!(list(&closed), None);
    }

    #[test]
    fn open_private_tasks_with_a_date_count() {
        let private = |title, time| {
            let mut occurrence = task(title, TODAY, time);
            occurrence.entry.visibility = Visibility::Private;
            occurrence
        };
        let mut done = private("Done", None);
        done.is_done = true;
        let mut deleted = private("Deleted", None);
        deleted.entry.task.trashed_at = Some(moment(TODAY, 1, 0));
        let mut some_day = private("Some day", None);
        some_day.due = None;
        let occurrences = vec![
            task("Shared", TODAY, None),
            done,
            deleted,
            some_day,
            private("Timed", Some(clock(15, 0))),
            private("Untimed", None),
        ];
        let expected = vec![
            private_time(TODAY, Some(moment(TODAY, 15, 0)), false),
            private_time(TODAY, None, false),
        ];
        let items = ScheduledItems {
            occurrences,
            ..items()
        };
        assert_eq!(list(&items), Some(expected));
    }

    #[test]
    fn an_event_counts_on_each_day_from_today_on() {
        let hours = Some((clock(15, 0), clock(16, 0)));
        let private = |first_day: Date, last_day: Date, visibility| {
            let mut entry = with_event(event("Trip", first_day, hours), |entry| {
                entry.visibility = visibility;
            });
            entry.last_day = last_day;
            entry
        };
        let yesterday = TODAY.yesterday().unwrap();
        let mut busy = event("Busy", TODAY, hours);
        busy.subject = CalendarSubject::Busy {
            member_id: ME,
            label: None,
        };
        let mut items = ScheduledItems {
            entries: vec![
                event("Shared", TODAY, hours),
                busy,
                private(yesterday, TODAY, EventVisibility::BusyOnly),
                private(TODAY, TOMORROW, EventVisibility::Private),
            ],
            ..items()
        };
        let begins = private_time(TODAY, Some(moment(TODAY, 15, 0)), true);
        let expected = vec![
            PrivateTime {
                ends: Some(moment(TODAY, 16, 0)),
                ..private_time(TODAY, Some(moment(yesterday, 15, 0)), true)
            },
            PrivateTime {
                ends: Some(moment(TOMORROW, 16, 0)),
                ..begins
            },
            private_time(TOMORROW, None, true),
        ];
        assert_eq!(list(&items), Some(expected));
        // Written by an app that allows any length.
        items.entries = vec![private(TODAY, Date::MAX, EventVisibility::Private)];
        assert_eq!(list(&items).unwrap().len(), 34);
    }

    #[test]
    fn events_of_a_feed_have_hours_only_if_it_reminds() {
        let hours = Some((clock(15, 0), clock(16, 0)));
        for (feed_id, at) in [
            (FEED_ID, Some(moment(TODAY, 15, 0))),
            (FeedId::from_bytes([6; 16]), None),
        ] {
            let entry = with_event(event("Shift", TODAY, hours), |entry| {
                entry.visibility = EventVisibility::Private;
                entry.event.source = EventSource::Feed(feed_id);
            });
            let items = ScheduledItems {
                entries: vec![entry],
                ..items()
            };
            let expected = PrivateTime {
                ends: Some(moment(TODAY, 16, 0)),
                ..private_time(TODAY, at, true)
            };
            assert_eq!(list(&items), Some(vec![expected]));
        }
    }
}
