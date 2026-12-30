//! What a week looks like on one sheet.

use std::collections::{BTreeMap, BTreeSet};

use jiff::{
    ToSpan,
    civil::{Date, DateTime, Time, Weekday},
};

use crate::{
    calendar_entries::CalendarEntries,
    event::{
        CalendarEntry, CalendarHours, CalendarSubject, DateRange, Event, EventRule, EventSource,
    },
    event_draft::{EventEntry, EventVisibility},
    event_schedule_factory::{move_to, start_of},
    household::{EventId, MemberId},
    local_time::LocalTime,
    routine::Routine,
    task::{DueTime, Rhythm},
    time_zone_conversion::TimeZoneConversion,
    week_plan::{
        PlanSymbol, SymbolTarget, WeekPlanDay, WeekPlanItem, WeekPlanScope, WeekPlanSources,
    },
};

const NOON: Time = Time::constant(12, 0, 0, 0);
const FIVE: Time = Time::constant(17, 0, 0, 0);

/// Makes the plan from what is there already. Nothing of it is stored.
#[derive(Debug)]
pub struct WeekPlanFactory;

impl WeekPlanFactory {
    /// Seven days from Monday on. Private events and those that only say that
    /// somebody is busy never get into it: the sheet hangs on the fridge.
    pub fn create(
        scope: &WeekPlanScope,
        mut sources: WeekPlanSources,
        local_time: &LocalTime,
    ) -> Vec<WeekPlanDay> {
        let is_shared = |entry: &EventEntry| entry.visibility == EventVisibility::Shared;
        sources.events.retain(is_shared);
        let week = find_week(scope.week_of.unwrap_or(local_time.today));
        let mut placed = match scope.week_of {
            Some(_) => list_events(&sources, week, local_time),
            None => list_usual_events(&sources, week, local_time),
        };
        let routines = sources.routines.iter();
        placed.extend(routines.flat_map(|routine| {
            let days = list_routine_days(routine, week, scope.week_of.is_some());
            let place = |day| place_routine(routine, day, &local_time.time_zone);
            days.into_iter().map(place).collect::<Vec<_>>()
        }));
        placed.retain(|(_, item)| concerns(scope, &item.person_ids));
        // What takes all day comes first.
        placed.sort_by(|(_, one), (_, other)| {
            (one.time, &one.title).cmp(&(other.time, &other.title))
        });
        let mut days = vec![WeekPlanDay::default(); 7];
        for (weekday, item) in placed {
            let day = &mut days[usize::from(weekday.to_monday_zero_offset().unsigned_abs())];
            let part = match item.time {
                Some(time) if time >= FIVE => &mut day.evening,
                Some(time) if time >= NOON => &mut day.afternoon,
                _ => &mut day.morning,
            };
            part.push(item);
        }
        days
    }
}

type PlacedItem = (Weekday, WeekPlanItem);

fn find_week(day: Date) -> DateRange {
    let since_monday = i64::from(day.weekday().to_monday_zero_offset());
    let first_day = day.saturating_sub(since_monday.days());
    DateRange {
        first_day,
        last_day: first_day.saturating_add(6.days()),
    }
}

/// Everything that takes place in this week.
fn list_events(
    sources: &WeekPlanSources,
    week: DateRange,
    local_time: &LocalTime,
) -> Vec<PlacedItem> {
    let events = sources.events.clone();
    let entries = CalendarEntries::list_between(events, Vec::new(), sources.me, week, local_time);
    let entries = entries.iter();
    entries
        .flat_map(|entry| place_event(sources, entry, 1, week))
        .collect()
}

/// Only what comes back every week or every few weeks. It is there whether or
/// not it takes place just now, so the rhythm counts and not its days.
fn list_usual_events(
    sources: &WeekPlanSources,
    week: DateRange,
    local_time: &LocalTime,
) -> Vec<PlacedItem> {
    let mut placed = Vec::new();
    // Another time zone can move it beyond the week.
    let around = DateRange {
        first_day: week.first_day.saturating_sub(7.days()),
        last_day: week.last_day.saturating_add(7.days()),
    };
    for entry in &sources.events {
        let Some((weekdays, every_weeks)) = find_usual_days(entry, week, local_time.today) else {
            continue;
        };
        let days = list_days(week).filter(|day| weekdays.contains(&day.weekday()));
        let once = days.filter_map(|day| {
            let mut once = entry.clone();
            once.event.time = move_to(&once.event.time, day)?;
            once.event.recurrence = None;
            Some(once)
        });
        let me = sources.me;
        let entries =
            CalendarEntries::list_between(once.collect(), Vec::new(), me, around, local_time);
        let entries = entries.iter();
        placed.extend(entries.flat_map(|entry| place_event(sources, entry, every_weeks, around)));
    }
    placed
}

/// On which weekdays it comes back, and every how many weeks.
fn find_usual_days(
    entry: &EventEntry,
    week: DateRange,
    today: Date,
) -> Option<(Vec<Weekday>, u16)> {
    let event = &entry.event;
    let recurrence = event.recurrence.as_ref()?;
    let is_over = recurrence.last_date.is_some_and(|last| last < today);
    let is_ahead = start_of(&event.time) > week.last_day;
    // Days off school are subscribed, too. They are no rhythm of ours.
    if is_over || is_ahead || matches!(event.source, EventSource::Feed(_)) {
        return None;
    }
    let EventRule::Rhythm(rhythm) = &recurrence.rule else {
        return None;
    };
    let every = rhythm.every.get();
    match &rhythm.rhythm {
        Rhythm::Weeks { weekdays } => Some((weekdays.clone(), every)),
        Rhythm::Days if every == 1 => Some((list_days(week).map(Date::weekday).collect(), 1)),
        Rhythm::Days if every.is_multiple_of(7) => Some((vec![rhythm.start.weekday()], every / 7)),
        Rhythm::Days | Rhythm::Months | Rhythm::Years => None,
    }
}

/// On its first day. What takes whole days or lasts longer than one is there
/// on every day it touches.
fn place_event(
    sources: &WeekPlanSources,
    entry: &CalendarEntry,
    every_weeks: u16,
    days: DateRange,
) -> Vec<PlacedItem> {
    let CalendarSubject::Event(occurrence) = &entry.subject else {
        return Vec::new();
    };
    let event = &occurrence.entry.event;
    let lasts_a_day = entry.hours.is_none_or(|CalendarHours { start, end }| {
        let nights = (entry.last_day - entry.first_day).get_days();
        nights > 1 || (nights == 1 && end >= start)
    });
    let last_day = if lasts_a_day {
        entry.last_day
    } else {
        entry.first_day
    };
    let touched = list_days(days).filter(|day| (entry.first_day..=last_day).contains(day));
    // Something that lasts for weeks is there once a day.
    let touched = touched.take(7);
    touched
        .map(|day| {
            let hours = entry.hours.filter(|_| day == entry.first_day);
            let item = WeekPlanItem {
                target: SymbolTarget::Event(event.event_id),
                title: event.title.clone(),
                symbol: find_symbol(event, &sources.event_symbols),
                time: hours.map(|hours| hours.start),
                every_weeks,
                person_ids: event.person_ids.clone(),
            };
            (day.weekday(), item)
        })
        .collect()
}

/// In the usual week also while it is paused.
/// A single day that was changed, or what goes on from a day on, keeps the
/// picture of its series until it gets one of its own.
fn find_symbol(event: &Event, symbols: &BTreeMap<EventId, PlanSymbol>) -> Option<PlanSymbol> {
    let of_series = || symbols.get(&event.series.or(event.continues)?.event_id);
    symbols.get(&event.event_id).or_else(of_series).cloned()
}

fn list_routine_days(routine: &Routine, week: DateRange, is_real_week: bool) -> Vec<Date> {
    let is_paused =
        |day: Date| is_real_week && routine.paused_until.is_some_and(|last| day <= last);
    let days = list_days(week).filter(|day| {
        routine.trashed_at.is_none()
            && routine.weekdays.contains(&day.weekday())
            && !is_paused(*day)
    });
    days.collect()
}

/// One box with its goal, not its steps.
fn place_routine(routine: &Routine, day: Date, time_zone: &str) -> PlacedItem {
    let goal = to_local(day, routine, time_zone);
    let person_ids = match routine.person_ids.is_empty() {
        true => routine.member_ids.clone(),
        false => routine.person_ids.clone(),
    };
    let item = WeekPlanItem {
        target: SymbolTarget::Routine(routine.routine_id),
        title: routine.title.clone(),
        symbol: routine.symbol.clone(),
        time: Some(goal.time()),
        every_weeks: 1,
        person_ids,
    };
    (goal.date().weekday(), item)
}

/// An unknown time zone leaves the time as it is.
fn to_local(day: Date, routine: &Routine, time_zone: &str) -> DateTime {
    let due = DueTime {
        time: routine.goal_time,
        time_zone: routine.time_zone.clone(),
    };
    TimeZoneConversion::to_timestamp(day, &due)
        .and_then(|at| TimeZoneConversion::to_datetime(at, time_zone))
        .unwrap_or_else(|_| day.to_datetime(routine.goal_time))
}

fn concerns(scope: &WeekPlanScope, person_ids: &BTreeSet<MemberId>) -> bool {
    match person_ids.is_empty() {
        true => scope.with_unassigned || scope.person_ids.is_empty(),
        false => scope.person_ids.is_empty() || !scope.person_ids.is_disjoint(person_ids),
    }
}

fn list_days(days: DateRange) -> impl Iterator<Item = Date> {
    let all = days.first_day.series(1.day());
    all.take_while(move |day| *day <= days.last_day)
}

#[cfg(test)]
mod tests {
    use std::num::NonZeroU16;

    use jiff::civil::date;

    use super::*;
    use crate::{
        event::{EventRecurrence, EventTime, SeriesLink, test_data::plain_event},
        household::{FeedId, Timestamp},
        reminder::test_data::{CHILD, ME, PARTNER, TODAY, ZONE, clock, local},
        routine::test_data::evening,
        task::Recurrence,
    };

    /// The Monday of the week of [`TODAY`], a Tuesday.
    const MONDAY: Date = date(2027, 1, 4);

    fn timed(day: Date, from: Time, end: Date, until: Time) -> EventTime {
        EventTime::Timed {
            start: day,
            start_time: from,
            end,
            end_time: until,
            time_zone: ZONE.into(),
        }
    }

    fn hour_from(day: Date, from: Time) -> EventTime {
        timed(day, from, day, from.saturating_add(59.minutes()))
    }

    fn event(title: &str, time: EventTime) -> EventEntry {
        EventEntry {
            event: Event {
                event_id: EventId::from_bytes([title.len() as u8; 16]),
                title: title.into(),
                time,
                recurrence: None,
                person_ids: BTreeSet::from([CHILD]),
                ..plain_event()
            },
            visibility: EventVisibility::Shared,
        }
    }

    fn recurring(mut entry: EventEntry, every: u16, rhythm: Rhythm) -> EventEntry {
        entry.event.recurrence = Some(EventRecurrence {
            rule: EventRule::Rhythm(Recurrence {
                start: start_of(&entry.event.time),
                every: NonZeroU16::new(every).unwrap(),
                rhythm,
            }),
            last_date: None,
        });
        entry
    }

    fn weekly(title: &str, day: Date, from: Time) -> EventEntry {
        let weekdays = vec![day.weekday()];
        recurring(
            event(title, hour_from(day, from)),
            1,
            Rhythm::Weeks { weekdays },
        )
    }

    fn sources(events: Vec<EventEntry>) -> WeekPlanSources {
        WeekPlanSources {
            me: ME,
            routines: Vec::new(),
            events,
            event_symbols: BTreeMap::new(),
        }
    }

    const USUAL: WeekPlanScope = WeekPlanScope {
        person_ids: BTreeSet::new(),
        with_unassigned: false,
        week_of: None,
    };

    fn week_of(day: Date) -> WeekPlanScope {
        WeekPlanScope {
            week_of: Some(day),
            ..USUAL
        }
    }

    fn create(scope: &WeekPlanScope, sources: WeekPlanSources) -> Vec<WeekPlanDay> {
        WeekPlanFactory::create(scope, sources, &local(TODAY, 12, 0))
    }

    /// The day from 0 for Monday, the part of the day, the time and the title.
    fn list(scope: &WeekPlanScope, sources: WeekPlanSources) -> Vec<String> {
        let mut lines = Vec::new();
        for (number, day) in create(scope, sources).into_iter().enumerate() {
            let parts = [("m", day.morning), ("a", day.afternoon), ("e", day.evening)];
            for (part, items) in parts {
                lines.extend(items.into_iter().map(|item| {
                    let time = item.time.map(|time| time.strftime(" %H:%M").to_string());
                    let time = time.unwrap_or_default();
                    let every = match item.every_weeks {
                        1 => String::new(),
                        weeks => format!(" /{weeks}"),
                    };
                    format!("{number}{part}{time} {}{every}", item.title)
                }));
            }
        }
        lines
    }

    #[test]
    fn the_usual_week_is_what_comes_back_every_week() {
        let day = date(2026, 9, 2);
        let on = |title, every, rhythm| {
            recurring(event(title, hour_from(day, clock(15, 0))), every, rhythm)
        };
        let twice = vec![Weekday::Monday, Weekday::Thursday];
        let events = vec![
            on("Music", 1, Rhythm::Weeks { weekdays: twice }),
            on(
                "Grandma",
                2,
                Rhythm::Weeks {
                    weekdays: vec![Weekday::Wednesday],
                },
            ),
            on("Club", 21, Rhythm::Days),
            on("Every three days", 3, Rhythm::Days),
            on("Council", 1, Rhythm::Months),
            on("Party", 1, Rhythm::Years),
            event("Once this week", hour_from(TODAY, clock(9, 0))),
        ];
        let expected = [
            "0a 15:00 Music",
            "2a 15:00 Club /3",
            "2a 15:00 Grandma /2",
            "3a 15:00 Music",
        ];
        assert_eq!(list(&USUAL, sources(events)), expected);
        let daily = on("Walk", 1, Rhythm::Days);
        assert_eq!(list(&USUAL, sources(vec![daily])).len(), 7);
    }

    #[test]
    fn a_single_day_off_does_not_change_the_usual_week() {
        let mut music = weekly("Music", MONDAY, clock(15, 0));
        music.event.excluded_days.insert(MONDAY);
        let expected = ["0a 15:00 Music"];
        assert_eq!(list(&USUAL, sources(vec![music.clone()])), expected);
        let none: [&str; 0] = [];
        assert_eq!(list(&week_of(TODAY), sources(vec![music.clone()])), none);
        let next_week = week_of(date(2027, 1, 17));
        assert_eq!(list(&next_week, sources(vec![music])), expected);
    }

    #[test]
    fn what_is_over_or_begins_later_is_not_usual() {
        let ends = |last_date| {
            let mut entry = weekly("Music", date(2026, 9, 1), clock(15, 0));
            entry.event.recurrence.as_mut().unwrap().last_date = Some(last_date);
            list(&USUAL, sources(vec![entry])).len()
        };
        assert_eq!(ends(TODAY), 1);
        assert_eq!(ends(MONDAY), 0);
        let begins = |day| list(&USUAL, sources(vec![weekly("Music", day, clock(15, 0))])).len();
        assert_eq!(begins(date(2027, 1, 10)), 1);
        assert_eq!(begins(date(2027, 1, 11)), 0);
    }

    #[test]
    fn calendars_of_others_are_there_only_in_a_real_week() {
        let mut entry = weekly("Match", MONDAY, clock(15, 0));
        entry.event.source = EventSource::Feed(FeedId::from_bytes([1; 16]));
        let mut unknown = entry.clone();
        unknown.event.recurrence.as_mut().unwrap().rule = EventRule::Imported("?".into());
        unknown.event.source = EventSource::Mentalibra;
        let both = || sources(vec![entry.clone(), unknown.clone()]);
        assert_eq!(list(&USUAL, both()).len(), 0);
        assert_eq!(list(&week_of(TODAY), both()).len(), 2);
    }

    /// The sheet hangs on the fridge.
    #[test]
    fn nothing_private_gets_into_the_plan() {
        for visibility in [EventVisibility::Private, EventVisibility::BusyOnly] {
            let mut entry = weekly("Secret", MONDAY, clock(15, 0));
            entry.visibility = visibility;
            for scope in [USUAL, week_of(TODAY)] {
                assert_eq!(list(&scope, sources(vec![entry.clone()])).len(), 0);
            }
        }
    }

    #[test]
    fn a_real_week_shows_what_happens_from_monday_to_sunday() {
        let sunday = date(2027, 1, 10);
        let events = || {
            sources(vec![
                event("Before", hour_from(date(2027, 1, 3), clock(9, 0))),
                event("First", hour_from(MONDAY, clock(9, 0))),
                event("Last", hour_from(sunday, clock(9, 0))),
                event("After", hour_from(date(2027, 1, 11), clock(9, 0))),
            ])
        };
        let expected = ["0m 09:00 First", "6m 09:00 Last"];
        for day in [MONDAY, TODAY, sunday] {
            assert_eq!(list(&week_of(day), events()), expected);
        }
    }

    #[test]
    fn a_day_has_three_parts() {
        let at = |title, hour, minute| event(title, hour_from(TODAY, clock(hour, minute)));
        let events = vec![
            at("Evening", 17, 0),
            at("Late", 16, 59),
            at("Noon", 12, 0),
            at("Early", 11, 59),
            at("Night", 0, 0),
            event(
                "Holiday",
                EventTime::AllDay {
                    first_day: TODAY,
                    last_day: TODAY,
                },
            ),
        ];
        let expected = [
            "1m Holiday",
            "1m 00:00 Night",
            "1m 11:59 Early",
            "1a 12:00 Noon",
            "1a 16:59 Late",
            "1e 17:00 Evening",
        ];
        assert_eq!(list(&week_of(TODAY), sources(events)), expected);
    }

    #[test]
    fn only_what_lasts_a_day_is_there_on_the_next_one() {
        let next = date(2027, 1, 6);
        let after = date(2027, 1, 7);
        let ten = clock(10, 0);
        for (end, until, expected) in [
            (next, clock(9, 59), vec!["1m 10:00 Trip"]),
            (next, ten, vec!["1m 10:00 Trip", "2m Trip"]),
            (
                after,
                clock(8, 0),
                vec!["1m 10:00 Trip", "2m Trip", "3m Trip"],
            ),
        ] {
            let trip = event("Trip", timed(TODAY, ten, end, until));
            assert_eq!(list(&week_of(TODAY), sources(vec![trip])), expected);
        }
        // It began before this week.
        let camp = EventTime::AllDay {
            first_day: date(2027, 1, 1),
            last_day: TODAY,
        };
        let expected = ["0m Camp", "1m Camp"];
        assert_eq!(
            list(&week_of(TODAY), sources(vec![event("Camp", camp)])),
            expected
        );
    }

    #[test]
    fn a_weekend_every_two_weeks_begins_again_on_monday() {
        let time = EventTime::AllDay {
            first_day: date(2026, 12, 26),
            last_day: date(2026, 12, 28),
        };
        let weekdays = vec![Weekday::Saturday];
        let entry = recurring(event("Dad", time), 2, Rhythm::Weeks { weekdays });
        let expected = ["0m Dad /2", "5m Dad /2", "6m Dad /2"];
        assert_eq!(list(&USUAL, sources(vec![entry])), expected);
    }

    #[test]
    fn an_event_far_away_is_on_the_day_it_is_here() {
        let mut call = weekly("Call", MONDAY, clock(20, 0));
        if let EventTime::Timed { time_zone, .. } = &mut call.event.time {
            *time_zone = "America/New_York".into();
        }
        let mut sunday = weekly("Sunday", date(2027, 1, 3), clock(20, 0));
        sunday.event.time = call.event.time.clone();
        sunday.event.time = move_to(&sunday.event.time, date(2027, 1, 3)).unwrap();
        let expected = ["0m 02:00 Sunday", "1m 02:00 Call"];
        assert_eq!(list(&USUAL, sources(vec![call, sunday])), expected);
    }

    #[test]
    fn a_routine_is_one_box_with_its_goal() {
        let mut routine = evening();
        routine.weekdays = vec![Weekday::Monday, Weekday::Tuesday];
        routine.symbol = Some(PlanSymbol("bed".into()));
        let list_with = |scope: &WeekPlanScope, routine: &Routine| {
            let routines = vec![routine.clone()];
            list(
                scope,
                WeekPlanSources {
                    routines,
                    ..sources(Vec::new())
                },
            )
        };
        let expected = ["0e 20:00 Evening", "1e 20:00 Evening"];
        assert_eq!(list_with(&USUAL, &routine), expected);
        assert_eq!(list_with(&week_of(TODAY), &routine), expected);
        routine.paused_until = Some(MONDAY);
        assert_eq!(list_with(&USUAL, &routine), expected);
        assert_eq!(list_with(&week_of(TODAY), &routine), expected[1..]);
        routine.time_zone = "Asia/Tokyo".into();
        assert_eq!(list_with(&USUAL, &routine)[0], "0a 12:00 Evening");
        routine.time_zone = "Nowhere".into();
        assert_eq!(list_with(&USUAL, &routine), expected);
        routine.trashed_at = Some(Timestamp { unix_millis: 1 });
        assert_eq!(list_with(&USUAL, &routine).len(), 0);
    }

    #[test]
    fn the_plan_is_for_the_chosen_persons() {
        let entry = |title, person_ids: &[MemberId]| {
            let mut entry = weekly(title, MONDAY, clock(15, 0));
            entry.event.person_ids = person_ids.iter().copied().collect();
            entry
        };
        let mut for_child = evening();
        for_child.title = "Of the child".into();
        let mut for_nobody = evening();
        for_nobody.title = "Of whoever does it".into();
        for_nobody.person_ids.clear();
        let all = || WeekPlanSources {
            routines: vec![for_child.clone(), for_nobody.clone()],
            ..sources(vec![
                entry("A", &[CHILD, PARTNER]),
                entry("B", &[PARTNER]),
                entry("C", &[]),
            ])
        };
        let list_for = |person_ids: &[MemberId], with_unassigned| {
            let scope = WeekPlanScope {
                person_ids: person_ids.iter().copied().collect(),
                with_unassigned,
                week_of: None,
            };
            let monday = create(&scope, all()).remove(0);
            let items = monday.afternoon.into_iter().chain(monday.evening);
            items.map(|item| item.title).collect::<Vec<_>>().join(", ")
        };
        let everything = "A, B, C, Of the child, Of whoever does it";
        assert_eq!(list_for(&[], false), everything);
        assert_eq!(list_for(&[CHILD], false), "A, Of the child");
        assert_eq!(list_for(&[CHILD], true), "A, C, Of the child");
        assert_eq!(list_for(&[ME], false), "Of whoever does it");
    }

    #[test]
    fn what_belongs_to_a_series_has_its_picture() {
        let series_id = EventId::from_bytes([99; 16]);
        let link = Some(SeriesLink {
            event_id: series_id,
            day: MONDAY,
        });
        let find_in = |series, continues, own: Option<&str>, of_series: Option<&str>| {
            let mut entry = event("Music", hour_from(MONDAY, clock(15, 0)));
            entry.event.series = series;
            entry.event.continues = continues;
            let symbols = [(entry.event.event_id, own), (series_id, of_series)].into_iter();
            let symbols = symbols.filter_map(|(id, name)| Some((id, PlanSymbol(name?.into()))));
            let sources = WeekPlanSources {
                event_symbols: symbols.collect(),
                ..sources(vec![entry])
            };
            let monday = create(&week_of(MONDAY), sources).remove(0);
            monday.afternoon[0].symbol.clone().map(|symbol| symbol.0)
        };
        for (series, continues) in [(link, None), (None, link)] {
            let find = |own, of_series| find_in(series, continues, own, of_series);
            assert_eq!(find(None, Some("music")).as_deref(), Some("music"));
            assert_eq!(find(Some("gift"), Some("music")).as_deref(), Some("gift"));
            assert_eq!(find(None, None), None);
        }
    }

    #[test]
    fn a_box_knows_its_picture_and_its_persons() {
        let entry = weekly("Music", MONDAY, clock(15, 0));
        let event_id = entry.event.event_id;
        let symbol = PlanSymbol("music".into());
        let mut sources = sources(vec![entry]);
        sources.event_symbols.insert(event_id, symbol.clone());
        let monday = create(&USUAL, sources).remove(0);
        let expected = WeekPlanItem {
            target: SymbolTarget::Event(event_id),
            title: "Music".into(),
            symbol: Some(symbol),
            time: Some(clock(15, 0)),
            every_weeks: 1,
            person_ids: BTreeSet::from([CHILD]),
        };
        assert_eq!(monday.afternoon, [expected]);
    }
}
