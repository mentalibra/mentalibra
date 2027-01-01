//! On which days events and busy blocks take place.

use std::collections::BTreeSet;

use jiff::{ToSpan, civil::Date};

use crate::{
    event::{
        BusyBlock, BusyOccurrence, BusyTime, DateRange, Event, EventOccurrence, EventRecurrence,
        EventRule, EventTime, SingleBusyTime,
    },
    event_draft::EventEntry,
    event_rules::{can_repeat, count_days, ends_after_start},
    event_schedule_factory::{move_to, start_of},
    recurrence_schedule::RecurrenceSchedule,
};

/// Calculates every time something takes place, never more than fit into the
/// days asked for, however many years it goes on.
#[derive(Debug)]
pub(crate) struct OccurrenceTimes;

impl OccurrenceTimes {
    /// Also returns what takes place once, on whatever day that is.
    pub fn list_events(entries: Vec<EventEntry>, days: DateRange) -> Vec<EventOccurrence> {
        let mut occurrences = Vec::new();
        for entry in entries {
            let event = &entry.event;
            let known = list_times(
                &event.time,
                event.recurrence.as_ref(),
                &event.excluded_days,
                days,
            );
            let has_unknown_days = known.is_none();
            let times = known.unwrap_or_else(|| vec![shorten(&event.time)]);
            occurrences.extend(times.into_iter().map(|time| EventOccurrence {
                entry: entry.clone(),
                time,
                has_unknown_days,
            }));
        }
        occurrences
    }

    /// When a series takes place on this day, also if the day is excluded.
    pub fn find_on(event: &Event, day: Date) -> Option<EventTime> {
        let days = DateRange {
            first_day: day,
            last_day: day,
        };
        let recurrence = event.recurrence.as_ref()?;
        let times = list_times(&event.time, Some(recurrence), &BTreeSet::new(), days)?;
        times.into_iter().find(|time| start_of(time) == day)
    }

    /// Leaves out blocks that end before they start. Only another device can
    /// have written such a one.
    pub fn list_busy_blocks(blocks: Vec<BusyBlock>, days: DateRange) -> Vec<BusyOccurrence> {
        let mut occurrences = Vec::new();
        for BusyBlock {
            member_id,
            time,
            label,
            ..
        } in blocks
        {
            let times = list_busy_times(time, days).into_iter();
            occurrences.extend(times.map(|time| BusyOccurrence {
                member_id,
                time,
                label: label.clone(),
            }));
        }
        occurrences
    }
}

fn list_busy_times(time: BusyTime, days: DateRange) -> Vec<SingleBusyTime> {
    let times = match time {
        BusyTime::Span { from, until } if from <= until => {
            return vec![SingleBusyTime::Span { from, until }];
        }
        BusyTime::Span { .. } => return Vec::new(),
        BusyTime::Days {
            first_day,
            last_day,
        } => vec![EventTime::AllDay {
            first_day,
            last_day,
        }],
        BusyTime::Recurring {
            time,
            recurrence,
            excluded_days,
        } => {
            let known = list_times(&time, Some(&recurrence), &excluded_days, days);
            known.unwrap_or_else(|| vec![shorten(&time)])
        }
    };
    let times = times.into_iter().filter(ends_after_start);
    times.map(SingleBusyTime::Event).collect()
}

/// Only the first day of something that lasts too long to come back. One with
/// a time keeps its start: elsewhere that can be another day.
fn shorten(time: &EventTime) -> EventTime {
    let mut short = time.clone();
    if can_repeat(time) {
        return short;
    }
    match &mut short {
        EventTime::AllDay {
            first_day,
            last_day,
        } => *last_day = *first_day,
        EventTime::Timed {
            start,
            start_time,
            end,
            end_time,
            ..
        } => (*end, *end_time) = (*start, *start_time),
    }
    short
}

/// `None` if it comes back in a way that makes no sense or that this app does
/// not know.
fn list_times(
    time: &EventTime,
    recurrence: Option<&EventRecurrence>,
    excluded_days: &BTreeSet<Date>,
    days: DateRange,
) -> Option<Vec<EventTime>> {
    let Some(EventRecurrence { rule, last_date }) = recurrence else {
        return Some(vec![time.clone()]);
    };
    let EventRule::Rhythm(recurrence) = rule else {
        return None;
    };
    let last_date = last_date.unwrap_or(Date::MAX);
    let makes_sense = ends_after_start(time) && can_repeat(time) && start_of(time) <= last_date;
    RecurrenceSchedule::find_first(recurrence)
        .ok()
        .filter(|_| makes_sense)?;
    // What began some days before can still go on.
    let days_before = (count_days(time) - 1).days();
    let days = DateRange {
        // It may be counted from an earlier day.
        first_day: (days.first_day.saturating_sub(days_before)).max(start_of(time)),
        last_day: days.last_day.min(last_date),
    };
    let dates = RecurrenceSchedule::list_between(recurrence, days).into_iter();
    let dates = dates.filter(|date| !excluded_days.contains(date));
    Some(dates.filter_map(|date| move_to(time, date)).collect())
}

#[cfg(test)]
mod tests {
    use jiff::civil::date;

    use super::*;
    use crate::{
        event::{BusyLabel, Event, test_data::*},
        event_draft::EventVisibility,
        household::{BusyId, MemberId, Timestamp},
        task::Rhythm,
    };

    const NO_DAYS: BTreeSet<Date> = BTreeSet::new();

    fn days(first_day: Date, last_day: Date) -> DateRange {
        DateRange {
            first_day,
            last_day,
        }
    }

    fn january() -> DateRange {
        days(date(2027, 1, 1), date(2027, 1, 31))
    }

    /// On which days it begins, for the event and its block alike, and
    /// whether the event has a hint.
    fn starts(
        time: &EventTime,
        recurrence: Option<EventRecurrence>,
        excluded_days: BTreeSet<Date>,
        range: DateRange,
    ) -> (Vec<Date>, bool) {
        let entry = EventEntry {
            event: Event {
                time: time.clone(),
                recurrence: recurrence.clone(),
                excluded_days: excluded_days.clone(),
                ..plain_event()
            },
            visibility: EventVisibility::Shared,
        };
        let events = OccurrenceTimes::list_events(vec![entry.clone()], range);
        // Whatever lasts too long to come back shows on its first day.
        let is_too_long = recurrence.is_some() && !can_repeat(time);
        let days = if is_too_long { 1 } else { count_days(time) };
        assert!(events.iter().all(|found| found.entry == entry));
        assert!(events.iter().all(|found| count_days(&found.time) == days));
        let has_hint = events.iter().any(|found| found.has_unknown_days);
        let events: Vec<_> = events.into_iter().map(|found| found.time).collect();
        if let Some(recurrence) = recurrence {
            let block = BusyTime::Recurring {
                time: time.clone(),
                recurrence,
                excluded_days,
            };
            let blocks = list_busy(block, range).into_iter();
            let expected: Vec<_> = events
                .iter()
                .filter(|time| ends_after_start(time))
                .collect();
            let blocks: Vec<_> = blocks
                .map(|time| match time {
                    SingleBusyTime::Event(time) => time,
                    SingleBusyTime::Span { .. } => panic!("not of a rhythm"),
                })
                .collect();
            assert_eq!(blocks.iter().collect::<Vec<_>>(), expected);
        }
        (events.iter().map(start_of).collect(), has_hint)
    }

    fn list_busy(time: BusyTime, range: DateRange) -> Vec<SingleBusyTime> {
        let block = BusyBlock {
            busy_id: BusyId::from_bytes([1; 16]),
            member_id: MemberId::from_bytes([2; 16]),
            time,
            label: Some(BusyLabel::Text("Judo".into())),
        };
        let found = OccurrenceTimes::list_busy_blocks(vec![block], range).into_iter();
        found
            .map(|found| {
                assert_eq!(found.member_id, MemberId::from_bytes([2; 16]));
                assert_eq!(found.label, Some(BusyLabel::Text("Judo".into())));
                found.time
            })
            .collect()
    }

    #[test]
    fn an_event_comes_back_until_its_last_date() {
        let tuesdays = [5, 12, 19, 26].map(|day| date(2027, 1, day));
        let list = |last_date, excluded: &[Date], range| {
            let excluded = excluded.iter().copied().collect();
            starts(
                &afternoon(DAY),
                Some(every_tuesday(last_date)),
                excluded,
                range,
            )
        };
        assert_eq!(list(None, &[], january()), (tuesdays.to_vec(), false));
        // The last date counts, also if it is no Tuesday.
        for last_date in [date(2027, 1, 19), date(2027, 1, 25)] {
            let found = list(Some(last_date), &[], january());
            assert_eq!(found, (tuesdays[..3].to_vec(), false));
        }
        let found = list(None, &[tuesdays[0], tuesdays[2]], january());
        assert_eq!(found, (vec![tuesdays[1], tuesdays[3]], false));
        let later = days(date(2031, 7, 1), date(2031, 7, 8));
        let expected = vec![date(2031, 7, 1), date(2031, 7, 8)];
        assert_eq!(list(None, &[], later), (expected, false));
        let before = days(date(2026, 1, 1), date(2027, 1, 4));
        assert_eq!(list(None, &[], before), (vec![], false));
    }

    #[test]
    fn what_began_before_the_first_day_can_still_go_on() {
        let tuesday = Some(every_tuesday(None));
        let list = |last_day, first_day| {
            let range = days(first_day, first_day);
            starts(&whole_days(DAY, last_day), tuesday.clone(), NO_DAYS, range).0
        };
        let until_thursday = date(2027, 1, 7);
        assert_eq!(list(until_thursday, date(2027, 1, 14)), [date(2027, 1, 12)]);
        assert_eq!(list(until_thursday, date(2027, 1, 15)), []);
        // 31 days, so that five of them overlap.
        assert_eq!(list(date(2027, 2, 4), date(2027, 3, 4)).len(), 5);
    }

    #[test]
    fn what_makes_no_sense_shows_only_once() {
        let broken = |recurrence| Some(recurrence);
        let tuesday = every_tuesday(None);
        let imported = EventRecurrence {
            rule: EventRule::Imported("FREQ=HOURLY".into()),
            last_date: None,
        };
        let EventRule::Rhythm(mut without_weekday) = tuesday.rule.clone() else {
            panic!("not imported");
        };
        without_weekday.rhythm = Rhythm::Weeks { weekdays: vec![] };
        let without_weekday = EventRecurrence {
            rule: EventRule::Rhythm(without_weekday),
            last_date: None,
        };
        let ended = every_tuesday(Some(date(2027, 1, 4)));
        for (time, recurrence) in [
            (afternoon(DAY), imported),
            (afternoon(DAY), without_weekday),
            (afternoon(DAY), ended),
            // 32 days, or nearly for ever.
            (whole_days(DAY, date(2027, 2, 5)), tuesday.clone()),
            (whole_days(DAY, Date::MAX), tuesday.clone()),
            (whole_days(DAY, date(2027, 1, 4)), tuesday),
        ] {
            let found = starts(&time, broken(recurrence), NO_DAYS, january());
            assert_eq!(found, (vec![DAY], true));
        }
    }

    #[test]
    fn what_takes_place_once_shows_once() {
        assert_eq!(
            starts(&afternoon(DAY), None, NO_DAYS, january()),
            (vec![DAY], false)
        );
        let whole = BusyTime::Days {
            first_day: DAY,
            last_day: DAY,
        };
        let expected = SingleBusyTime::Event(whole_days(DAY, DAY));
        assert_eq!(list_busy(whole, january()), [expected]);
        let span = |from, until| {
            let at = |unix_millis| Timestamp { unix_millis };
            let time = BusyTime::Span {
                from: at(from),
                until: at(until),
            };
            list_busy(time, january()).len()
        };
        assert_eq!([span(1, 2), span(1, 1), span(2, 1)], [1, 1, 0]);
        let backwards = BusyTime::Days {
            first_day: DAY,
            last_day: DAY.yesterday().unwrap(),
        };
        assert_eq!(list_busy(backwards, january()), []);
    }

    #[test]
    fn a_day_is_found_only_if_the_series_begins_on_it() {
        let series = Event {
            time: whole_days(DAY, date(2027, 1, 7)),
            ..full_event()
        };
        let excluded = date(2027, 1, 12);
        let expected = whole_days(excluded, date(2027, 1, 14));
        assert_eq!(OccurrenceTimes::find_on(&series, excluded), Some(expected));
        assert_eq!(OccurrenceTimes::find_on(&series, date(2027, 1, 13)), None);
        assert_eq!(OccurrenceTimes::find_on(&plain_event(), DAY), None);
    }
}
