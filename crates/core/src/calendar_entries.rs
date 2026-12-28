//! What is in the calendar on some days.

use jiff::{
    ToSpan,
    civil::{Date, DateTime, Time},
};

use crate::{
    busy_blocks::BusyBlocks,
    event::{
        BusyBlock, BusyOccurrence, CalendarEntry, CalendarHours, CalendarSubject, DateRange,
        EventOccurrence, EventTime, SingleBusyTime,
    },
    event_draft::EventEntry,
    household::MemberId,
    local_time::LocalTime,
    occurrence_times::OccurrenceTimes,
    task::DueTime,
    time_zone_conversion::TimeZoneConversion,
};

/// Brings events and busy blocks together, on the clock of this device.
#[derive(Debug)]
pub struct CalendarEntries;

impl CalendarEntries {
    /// Everything that touches one of these days, without the trash and
    /// without my own blocks whose events are there.
    pub fn list_between(
        mut entries: Vec<EventEntry>,
        blocks: Vec<BusyBlock>,
        me: MemberId,
        days: DateRange,
        local_time: &LocalTime,
    ) -> Vec<CalendarEntry> {
        entries.retain(|entry| entry.event.trashed_at.is_none());
        let blocks = BusyBlocks::remove_own(blocks, &entries, me);
        // Between the first and the last time zone lie 26 hours.
        let wider = DateRange {
            first_day: days.first_day.saturating_sub(2.days()),
            last_day: days.last_day.saturating_add(2.days()),
        };
        let time_zone = &local_time.time_zone;
        let events = OccurrenceTimes::list_events(entries, wider).into_iter();
        let events = events.map(|occurrence| convert_event(occurrence, time_zone));
        let blocks = OccurrenceTimes::list_busy_blocks(blocks, wider).into_iter();
        let blocks = blocks.map(|occurrence| convert_busy_block(occurrence, time_zone));
        events
            .chain(blocks)
            .filter(|entry| entry.first_day <= days.last_day && days.first_day <= entry.last_day)
            .collect()
    }
}

fn convert_event(occurrence: EventOccurrence, time_zone: &str) -> CalendarEntry {
    let time = occurrence.time.clone();
    create_entry(
        CalendarSubject::Event(Box::new(occurrence)),
        &time,
        time_zone,
    )
}

fn convert_busy_block(occurrence: BusyOccurrence, time_zone: &str) -> CalendarEntry {
    let BusyOccurrence {
        member_id,
        time,
        label,
    } = occurrence;
    let subject = CalendarSubject::Busy { member_id, label };
    match &time {
        SingleBusyTime::Event(time) => create_entry(subject, time, time_zone),
        SingleBusyTime::Span { from, until } => {
            // Only a time after the year 9999 cannot be converted.
            let local =
                |at| TimeZoneConversion::to_datetime(at, time_zone).unwrap_or(DateTime::MAX);
            create_timed(subject, local(*from), local(*until))
        }
    }
}

fn create_entry(subject: CalendarSubject, time: &EventTime, time_zone: &str) -> CalendarEntry {
    match time {
        EventTime::AllDay {
            first_day,
            last_day,
        } => CalendarEntry {
            subject,
            first_day: *first_day,
            // Whatever ends before it starts shows at least once.
            last_day: *last_day.max(first_day),
            hours: None,
        },
        EventTime::Timed {
            start,
            start_time,
            end,
            end_time,
            time_zone: there,
        } => {
            // An unknown time zone leaves the time as it is.
            let local = |date: Date, time: Time| {
                let due = DueTime {
                    time,
                    time_zone: there.clone(),
                };
                TimeZoneConversion::to_timestamp(date, &due)
                    .and_then(|at| TimeZoneConversion::to_datetime(at, time_zone))
                    .unwrap_or_else(|_| date.to_datetime(time))
            };
            create_timed(subject, local(*start, *start_time), local(*end, *end_time))
        }
    }
}

fn create_timed(subject: CalendarSubject, start: DateTime, end: DateTime) -> CalendarEntry {
    let end = end.max(start);
    let ends_at_midnight = end.time() == Time::midnight() && end.date() > start.date();
    CalendarEntry {
        subject,
        first_day: start.date(),
        last_day: if ends_at_midnight {
            end.date().saturating_sub(1.day())
        } else {
            end.date()
        },
        hours: Some(CalendarHours {
            start: start.time(),
            end: end.time(),
        }),
    }
}

#[cfg(test)]
mod tests {
    use jiff::civil::{date, time};

    use super::*;
    use crate::{
        busy_block_factory::BusyBlockFactory,
        event::{Event, EventRecurrence, test_data::*},
        event_draft::EventVisibility,
        household::{BusyId, Timestamp},
    };

    const ME: MemberId = MemberId::from_bytes([2; 16]);
    const OTHER: MemberId = MemberId::from_bytes([4; 16]);
    const BERLIN: &str = "Europe/Berlin";
    const NEW_YORK: &str = "America/New_York";

    fn timed(start: DateTime, end: DateTime, time_zone: &str) -> EventTime {
        EventTime::Timed {
            start: start.date(),
            start_time: start.time(),
            end: end.date(),
            end_time: end.time(),
            time_zone: time_zone.into(),
        }
    }

    fn entry(time: EventTime, recurrence: Option<EventRecurrence>) -> EventEntry {
        EventEntry {
            event: Event {
                time,
                recurrence,
                busy_id: Some(BusyId::from_bytes([9; 16])),
                ..plain_event()
            },
            visibility: EventVisibility::BusyOnly,
        }
    }

    fn local_time(time_zone: &str) -> LocalTime {
        LocalTime {
            now: Timestamp { unix_millis: 0 },
            today: DAY,
            time_zone: time_zone.into(),
        }
    }

    type Shown = (Date, Date, Option<(Time, Time)>);

    /// What the calendar of this device shows on these days, the same for the
    /// event and for its block.
    fn list(entry: &EventEntry, days: [Date; 2], time_zone: &str) -> Vec<Shown> {
        let days = DateRange {
            first_day: days[0],
            last_day: days[1],
        };
        let list = |entries: Vec<EventEntry>, blocks| -> Vec<Shown> {
            let local_time = local_time(time_zone);
            CalendarEntries::list_between(entries, blocks, ME, days, &local_time)
                .into_iter()
                .map(|entry| {
                    let hours = entry.hours.map(|hours| (hours.start, hours.end));
                    (entry.first_day, entry.last_day, hours)
                })
                .collect()
        };
        let events = list(vec![entry.clone()], vec![]);
        let block = BusyBlockFactory::create(entry, OTHER).unwrap();
        assert_eq!(list(vec![], vec![block]), events);
        events
    }

    fn once(time: EventTime, days: [Date; 2], time_zone: &str) -> Vec<Shown> {
        list(&entry(time, None), days, time_zone)
    }

    const NEXT: Date = date(2027, 1, 6);

    #[test]
    fn a_time_shows_on_the_clock_of_the_device() {
        let time = afternoon(DAY);
        let hours = |start: i8, end: i8| Some((at(start), at(end)));
        let here = vec![(DAY, DAY, hours(15, 16))];
        assert_eq!(once(time.clone(), [DAY, DAY], BERLIN), here);
        let there = vec![(DAY, DAY, hours(9, 10))];
        assert_eq!(once(time, [DAY, DAY], NEW_YORK), there);
        // In Tokyo it is the next day.
        let late = timed(DAY.at(20, 0, 0, 0), DAY.at(21, 0, 0, 0), BERLIN);
        let tomorrow = vec![(NEXT, NEXT, hours(4, 5))];
        assert_eq!(once(late.clone(), [NEXT, NEXT], "Asia/Tokyo"), tomorrow);
        assert_eq!(once(late, [DAY, DAY], "Asia/Tokyo"), []);
        let early = timed(DAY.at(1, 0, 0, 0), DAY.at(2, 0, 0, 0), BERLIN);
        let yesterday = DAY.yesterday().unwrap();
        let expected = vec![(yesterday, yesterday, hours(19, 20))];
        assert_eq!(once(early, [yesterday, yesterday], NEW_YORK), expected);
    }

    fn at(hour: i8) -> Time {
        time(hour, 0, 0, 0)
    }

    #[test]
    fn an_event_until_midnight_does_not_touch_the_next_day() {
        let until = |end| timed(DAY.at(22, 0, 0, 0), end, BERLIN);
        let midnight = until(NEXT.at(0, 0, 0, 0));
        let expected = vec![(DAY, DAY, Some((at(22), at(0))))];
        assert_eq!(once(midnight.clone(), [DAY, NEXT], BERLIN), expected);
        assert_eq!(once(midnight, [NEXT, NEXT], BERLIN), []);
        let longer = once(until(NEXT.at(1, 0, 0, 0)), [NEXT, NEXT], BERLIN);
        assert_eq!(longer, [(DAY, NEXT, Some((at(22), at(1))))]);
        let moment = timed(DAY.at(0, 0, 0, 0), DAY.at(0, 0, 0, 0), BERLIN);
        assert_eq!(once(moment, [DAY, DAY], BERLIN)[0].1, DAY);
    }

    #[test]
    fn whole_days_are_the_same_days_everywhere() {
        let expected = vec![(DAY, NEXT, None)];
        for days in [[DAY, DAY], [NEXT, NEXT], [DAY, NEXT]] {
            assert_eq!(once(whole_days(DAY, NEXT), days, "Asia/Tokyo"), expected);
        }
        let after = NEXT.tomorrow().unwrap();
        assert_eq!(once(whole_days(DAY, NEXT), [after, after], BERLIN), []);
        let before = DAY.yesterday().unwrap();
        assert_eq!(once(whole_days(DAY, NEXT), [before, before], BERLIN), []);
    }

    #[test]
    fn a_rhythm_keeps_its_time_after_a_clock_change() {
        let entry = entry(afternoon(DAY), Some(every_tuesday(None)));
        let summer = date(2027, 6, 1);
        let days = |day: Date| [day, day];
        let hours = Some((at(15), at(16)));
        assert_eq!(
            list(&entry, days(summer), BERLIN),
            [(summer, summer, hours)]
        );
        // Clocks change on other days in New York.
        let march = date(2027, 3, 16);
        let earlier = Some((at(10), at(11)));
        assert_eq!(
            list(&entry, days(march), NEW_YORK),
            [(march, march, earlier)]
        );
    }

    #[test]
    fn a_rhythm_that_is_on_another_day_here_is_not_missed_at_the_edge() {
        let time = timed(DAY.at(0, 30, 0, 0), DAY.at(1, 0, 0, 0), BERLIN);
        let entry = entry(time, Some(every_tuesday(None)));
        let monday = date(2027, 1, 11);
        let expected = (monday, monday, Some((time_of(18, 30), at(19))));
        assert_eq!(list(&entry, [monday, monday], NEW_YORK), [expected]);
        assert_eq!(
            list(&entry, [date(2027, 1, 12), date(2027, 1, 17)], NEW_YORK),
            []
        );
    }

    fn time_of(hour: i8, minute: i8) -> Time {
        time(hour, minute, 0, 0)
    }

    #[test]
    fn a_time_that_a_clock_change_skips_does_not_end_before_it_starts() {
        let day = date(2027, 3, 28);
        let skipped = timed(day.at(2, 30, 0, 0), day.at(3, 0, 0, 0), BERLIN);
        let entry = entry(skipped, None);
        let days = DateRange {
            first_day: day,
            last_day: day,
        };
        let found =
            CalendarEntries::list_between(vec![entry], vec![], ME, days, &local_time(BERLIN));
        let hours = found[0].hours.unwrap();
        assert_eq!((hours.start, hours.end), (time_of(3, 30), time_of(3, 30)));
    }

    #[test]
    fn an_event_nobody_can_place_still_shows() {
        let unknown = timed(DAY.at(9, 0, 0, 0), DAY.at(10, 0, 0, 0), "Moon/Crater");
        let backwards = whole_days(DAY, date(2026, 12, 1));
        let show = |time| {
            let days = DateRange {
                first_day: DAY,
                last_day: DAY,
            };
            let here = local_time(NEW_YORK);
            CalendarEntries::list_between(vec![entry(time, None)], vec![], ME, days, &here)
        };
        let shown = show(unknown);
        assert_eq!(shown[0].hours.unwrap().start, at(9));
        assert_eq!(show(backwards).len(), 1);
    }

    #[test]
    fn my_own_block_and_the_trash_do_not_show() {
        let entry = entry(afternoon(DAY), None);
        let days = DateRange {
            first_day: DAY,
            last_day: DAY,
        };
        let list = |entries: Vec<EventEntry>, by| {
            let block = BusyBlockFactory::create(&entry, by).unwrap();
            let here = local_time(BERLIN);
            CalendarEntries::list_between(entries, vec![block], ME, days, &here).len()
        };
        assert_eq!(list(vec![entry.clone()], ME), 1);
        // My private area is closed.
        assert_eq!(list(vec![], ME), 1);
        assert_eq!(list(vec![entry.clone()], OTHER), 2);
        let mut trashed = entry.clone();
        trashed.event.trashed_at = Some(Timestamp { unix_millis: 1 });
        assert_eq!(list(vec![trashed], OTHER), 1);
    }

    #[test]
    fn a_rhythm_is_found_even_at_the_other_end_of_the_world() {
        let (first, last) = ("Pacific/Kiritimati", "Etc/GMT+12");
        let at = |hour| time(hour, 30, 0, 0);
        for (from, start, to, day) in [
            (first, at(0), last, date(2027, 1, 3)),
            (last, at(22), first, date(2027, 1, 7)),
        ] {
            let end = start.saturating_add(1.hour());
            let time = timed(DAY.to_datetime(start), DAY.to_datetime(end), from);
            let entry = entry(time, Some(every_tuesday(None)));
            assert_eq!(list(&entry, [day, day], to).len(), 1);
        }
    }

    #[test]
    fn a_rhythm_that_lasts_too_long_shows_where_it_starts() {
        let start = date(2027, 1, 1).at(0, 30, 0, 0);
        let range = [date(2026, 12, 25), date(2027, 1, 20)];
        let list = |end: DateTime| {
            let entry = entry(timed(start, end, BERLIN), Some(every_tuesday(None)));
            list(&entry, range, NEW_YORK)
        };
        let (day, at) = (date(2026, 12, 31), time(18, 30, 0, 0));
        let expected = [(day, day, Some((at, at)))];
        assert_eq!(list(date(2027, 2, 1).at(0, 30, 0, 0)), expected);
        // Until midnight it is just not too long.
        assert_ne!(list(date(2027, 2, 1).at(0, 0, 0, 0)), expected);
    }
}
