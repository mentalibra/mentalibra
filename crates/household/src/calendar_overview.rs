//! What the calendar page shows.

use std::cmp::Reverse;

use jiff::{
    ToSpan,
    civil::{Date, Weekday},
};
use mentalibra_core::{
    event::{BusyLabel, CalendarEntry, CalendarSubject, DateRange, EventOccurrence, EventSource},
    event_draft::{EventEntry, EventVisibility},
    event_rules::EventRules,
    feed::Feed,
    household::MemberId,
    visibility::Visibility,
};

use crate::dialog::{
    CalendarDay, CalendarRow, CalendarRowSubject, CalendarView, EventKey, EventSummary, PersonName,
};

/// Whom and what the calendar can name.
#[derive(Debug, Clone, Copy)]
pub(crate) struct CalendarNames<'a> {
    pub persons: &'a [PersonName],
    pub feeds: &'a [Feed],
}

/// Sorts events into days.
#[derive(Debug)]
pub(crate) struct CalendarOverview;

impl CalendarOverview {
    /// The whole weeks to show, from Monday to Sunday.
    pub fn find_days(view: CalendarView, date: Date) -> DateRange {
        let (first, last) = match view {
            CalendarView::Week => (date, date),
            CalendarView::Month => (date.first_of_month(), date.last_of_month()),
        };
        let since_monday = first.weekday().since(Weekday::Monday);
        let until_sunday = Weekday::Sunday.since(last.weekday());
        DateRange {
            first_day: first.saturating_sub(since_monday.days()),
            last_day: last.saturating_add(until_sunday.days()),
        }
    }

    /// 35 days from yesterday on. That is as far as reminders look ahead.
    pub fn find_upcoming_days(today: Date) -> DateRange {
        DateRange {
            first_day: today.saturating_sub(1.day()),
            last_day: today.saturating_add(33.days()),
        }
    }

    /// Each day with everything that touches it.
    pub fn build(
        days: DateRange,
        mut entries: Vec<CalendarEntry>,
        names: CalendarNames<'_>,
    ) -> Vec<CalendarDay> {
        // The same order on every day and every device.
        entries.sort_by_cached_key(|entry| {
            let (title, created) = match &entry.subject {
                CalendarSubject::Event(occurrence) => {
                    let event = &occurrence.entry.event;
                    (
                        event.title.clone(),
                        Some((event.created_at, event.event_id)),
                    )
                }
                CalendarSubject::Busy { member_id, .. } => (member_id.to_string(), None),
            };
            (created.is_none(), title, created)
        });
        days.first_day
            .series(1.day())
            .take_while(|date| *date <= days.last_day)
            .map(|date| CalendarDay {
                date,
                rows: list_rows(date, &entries, names),
            })
            .collect()
    }

    /// The events in the trash, the latest first.
    pub fn list_deleted(
        mut entries: Vec<EventEntry>,
        names: CalendarNames<'_>,
    ) -> Vec<EventSummary> {
        entries.retain(|entry| entry.event.trashed_at.is_some());
        entries.sort_by_key(|EventEntry { event, .. }| {
            (Reverse(event.trashed_at), event.created_at, event.event_id)
        });
        let entries = entries.into_iter().map(|entry| EventOccurrence {
            time: entry.event.time.clone(),
            has_unknown_days: false,
            entry,
        });
        entries
            .map(|occurrence| create_summary(&occurrence, names))
            .collect()
    }
}

fn list_rows(date: Date, entries: &[CalendarEntry], names: CalendarNames<'_>) -> Vec<CalendarRow> {
    let entries = entries.iter();
    let touches = |entry: &&CalendarEntry| entry.first_day <= date && date <= entry.last_day;
    let mut rows: Vec<_> = entries
        .filter(touches)
        .map(|entry| CalendarRow {
            start: entry
                .hours
                .filter(|_| entry.first_day == date)
                .map(|hours| hours.start),
            end: entry
                .hours
                .filter(|_| entry.last_day == date)
                .map(|hours| hours.end),
            is_notice: EventRules::is_notice(entry),
            subject: match &entry.subject {
                CalendarSubject::Event(occurrence) => {
                    CalendarRowSubject::Event(Box::new(create_summary(occurrence, names)))
                }
                CalendarSubject::Busy { member_id, label } => {
                    create_busy(*member_id, label.clone(), names.persons)
                }
            },
        })
        .collect();
    // What began before comes first, like whole days.
    rows.sort_by_key(|row| row.start);
    rows
}

fn create_busy(
    member_id: MemberId,
    label: Option<BusyLabel>,
    persons: &[PersonName],
) -> CalendarRowSubject {
    let person = find_person(member_id, persons);
    CalendarRowSubject::Busy {
        name: person.map(|person| person.name.clone()),
        is_me: person.is_some_and(|person| person.is_me),
        label,
    }
}

/// Nobody is named who does not belong to the household any more.
fn create_summary(occurrence: &EventOccurrence, names: CalendarNames<'_>) -> EventSummary {
    let EventOccurrence {
        entry,
        time,
        has_unknown_days,
    } = occurrence;
    let event = &entry.event;
    EventSummary {
        key: EventKey {
            event_id: event.event_id.to_string(),
            is_private: entry.visibility != EventVisibility::Shared,
        },
        draft: entry.into(),
        time: time.clone(),
        is_recurring: event.recurrence.is_some(),
        has_unknown_days: *has_unknown_days,
        can_edit: EventRules::can_edit(entry),
        person_names: event
            .person_ids
            .iter()
            .filter_map(|id| find_person(*id, names.persons))
            .map(|person| person.name.clone())
            .collect(),
        feed_name: find_feed(entry, names.feeds).map(|feed| feed.name.clone()),
    }
}

/// Only one that is as private as the event. Other members can write any
/// identifier into the family area.
fn find_feed<'a>(entry: &EventEntry, feeds: &'a [Feed]) -> Option<&'a Feed> {
    let is_shared = entry.visibility == EventVisibility::Shared;
    let mut feeds = feeds.iter();
    feeds.find(|feed| {
        entry.event.source == EventSource::Feed(feed.feed_id)
            && is_shared == (feed.visibility == Visibility::Shared)
    })
}

fn find_person(id: MemberId, persons: &[PersonName]) -> Option<&PersonName> {
    let id = id.to_string();
    persons.iter().find(|person| person.person_id == id)
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use jiff::civil::{Time, date, time};
    use mentalibra_core::{
        event::{BusyReason, CalendarHours, Event, EventSource, EventTime},
        household::{EventId, Timestamp},
    };

    use super::*;

    const DAY: Date = date(2027, 1, 5);

    fn days(first_day: Date, last_day: Date) -> DateRange {
        DateRange {
            first_day,
            last_day,
        }
    }

    #[test]
    fn a_week_begins_on_monday_and_a_month_shows_whole_weeks() {
        let find = CalendarOverview::find_days;
        let week = days(date(2026, 12, 28), date(2027, 1, 3));
        for day in [week.first_day, date(2027, 1, 1), week.last_day] {
            assert_eq!(find(CalendarView::Week, day), week);
        }
        let january = days(date(2026, 12, 28), date(2027, 1, 31));
        assert_eq!(find(CalendarView::Month, DAY), january);
        // Exactly four weeks.
        let february = days(date(2027, 2, 1), date(2027, 2, 28));
        assert_eq!(find(CalendarView::Month, date(2027, 2, 28)), february);
        // Six weeks are the most.
        let may = days(date(2027, 4, 26), date(2027, 6, 6));
        assert_eq!(find(CalendarView::Month, date(2027, 5, 9)), may);
        assert_eq!(find(CalendarView::Week, Date::MAX).last_day, Date::MAX);
    }

    #[test]
    fn reminders_look_ahead_35_days_from_yesterday_on() {
        let expected = days(date(2027, 1, 4), date(2027, 2, 7));
        assert_eq!(CalendarOverview::find_upcoming_days(DAY), expected);
        let last = CalendarOverview::find_upcoming_days(Date::MAX);
        assert_eq!(last.last_day, Date::MAX);
    }

    fn event(title: &str, visibility: EventVisibility, trashed_at: Option<i64>) -> EventEntry {
        EventEntry {
            event: Event {
                event_id: EventId::from_bytes([1; 16]),
                source: EventSource::Mentalibra,
                title: title.into(),
                place: None,
                time: EventTime::AllDay {
                    first_day: DAY,
                    last_day: DAY,
                },
                recurrence: None,
                excluded_days: BTreeSet::new(),
                series: None,
                continues: None,
                person_ids: BTreeSet::from([member(3), member(8)]),
                busy_id: None,
                busy_reason: BusyReason::BusyOnly,
                created_at: Timestamp { unix_millis: 1 },
                trashed_at: trashed_at.map(|unix_millis| Timestamp { unix_millis }),
            },
            visibility,
        }
    }

    const fn member(number: u8) -> MemberId {
        MemberId::from_bytes([number; 16])
    }

    fn persons() -> Vec<PersonName> {
        let person = |number, name: &str, is_me| PersonName {
            person_id: member(number).to_string(),
            name: name.into(),
            is_member: true,
            is_me,
        };
        vec![person(3, "Alex", true), person(4, "Robin", false)]
    }

    const fn names(persons: &[PersonName]) -> CalendarNames<'_> {
        CalendarNames {
            persons,
            feeds: &[],
        }
    }

    fn at(hour: i8) -> Time {
        time(hour, 0, 0, 0)
    }

    fn entry(
        title: &str,
        first_day: Date,
        last_day: Date,
        hours: Option<[i8; 2]>,
    ) -> CalendarEntry {
        let entry = event(title, EventVisibility::Shared, None);
        CalendarEntry {
            subject: CalendarSubject::Event(Box::new(EventOccurrence {
                time: entry.event.time.clone(),
                entry,
                has_unknown_days: false,
            })),
            first_day,
            last_day,
            hours: hours.map(|[start, end]| CalendarHours {
                start: at(start),
                end: at(end),
            }),
        }
    }

    /// The titles of each day, with the hours that show there.
    fn list(entries: Vec<CalendarEntry>, range: DateRange) -> Vec<Vec<String>> {
        let days = CalendarOverview::build(range, entries, names(&persons())).into_iter();
        days.map(|day| {
            let rows = day.rows.into_iter();
            rows.map(|row| {
                let hour =
                    |time: Option<Time>| time.map_or("-".into(), |time| time.hour().to_string());
                let title = match row.subject {
                    CalendarRowSubject::Event(event) => event.draft.title,
                    CalendarRowSubject::Busy { name, is_me, label } => {
                        format!("{name:?} {is_me} {label:?}")
                    }
                };
                format!("{title} {} {}", hour(row.start), hour(row.end))
            })
            .collect()
        })
        .collect()
    }

    #[test]
    fn whole_days_come_first_then_what_starts_first() {
        let (before, after) = (date(2027, 1, 4), date(2027, 1, 6));
        let entries = vec![
            entry("Late", DAY, DAY, Some([15, 16])),
            entry("Early", DAY, DAY, Some([8, 9])),
            entry("Party", DAY, after, Some([20, 2])),
            entry("Fair", before, after, None),
            entry("Another fair", DAY, DAY, None),
        ];
        let expected = [
            vec!["Fair - -"],
            vec![
                "Another fair - -",
                "Fair - -",
                "Early 8 9",
                "Late 15 16",
                "Party 20 -",
            ],
            vec!["Fair - -", "Party - 2"],
        ];
        assert_eq!(list(entries, days(before, after)), expected);
    }

    #[test]
    fn a_block_names_the_person_and_only_the_reason_they_tell() {
        let busy = |number| CalendarEntry {
            subject: CalendarSubject::Busy {
                member_id: member(number),
                label: (number == 4).then(|| BusyLabel::Text("Teeth".into())),
            },
            ..entry("", DAY, DAY, Some([8, 9]))
        };
        let event = entry("Judo", DAY, DAY, Some([8, 9]));
        let shown = list(vec![busy(4), busy(3), busy(7), event], days(DAY, DAY));
        let expected = [
            "Judo 8 9",
            "Some(\"Alex\") true None 8 9",
            "Some(\"Robin\") false Some(Text(\"Teeth\")) 8 9",
            "None false None 8 9",
        ];
        assert_eq!(shown, [expected]);
    }

    #[test]
    fn an_event_tells_whom_it_is_about_and_who_sees_it() {
        use EventVisibility::{BusyOnly, Private, Shared};
        for (visibility, is_private) in [(Shared, false), (BusyOnly, true), (Private, true)] {
            let deleted = vec![event("Judo", visibility, Some(1))];
            let summary = CalendarOverview::list_deleted(deleted, names(&persons())).remove(0);
            assert_eq!(summary.key.is_private, is_private);
            assert_eq!(summary.draft.visibility, visibility);
            assert_eq!(summary.person_names, ["Alex"]);
            assert!(summary.can_edit && !summary.is_recurring);
        }
    }

    #[test]
    fn the_trash_begins_with_the_latest() {
        let shared = |title, at| event(title, EventVisibility::Shared, at);
        let entries = vec![
            shared("First", Some(1)),
            shared("There", None),
            shared("Second", Some(2)),
        ];
        let deleted = CalendarOverview::list_deleted(entries, names(&persons())).into_iter();
        let titles: Vec<_> = deleted.map(|event| event.draft.title).collect();
        assert_eq!(titles, ["Second", "First"]);
    }
}
