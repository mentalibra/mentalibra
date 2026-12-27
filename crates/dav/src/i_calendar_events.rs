//! What a calendar of others holds.

use std::collections::BTreeSet;

use calcard::{
    common::{PartialDateTime, timezone::Tz},
    icalendar::{
        ICalendar, ICalendarComponent, ICalendarComponentType, ICalendarEntry,
        ICalendarParameterName, ICalendarProperty, ICalendarStatus, ICalendarValue,
        timezone::TzResolver,
    },
};
use jiff::{
    SignedDuration,
    civil::{Date, DateTime, Time},
    tz::TimeZone,
};
use mentalibra_core::{
    event::{EventContent, EventRecurrence, EventRule, EventTime},
    feed::{FeedContent, ServerEvent},
};

use crate::i_calendar_rule_conversion::ICalendarRuleConversion;

/// Stands for no time zone at all. Every device shows the time as it is.
const FLOATING: &str = "Floating";

/// Stands for days that no single rule describes.
const FURTHER_DAYS: &str = "RDATE";

/// Nobody leaves out more days of a series.
const MAX_EXCLUDED_DAYS: usize = 1_000;

/// Reads events the way this app understands them.
#[derive(Debug)]
pub(crate) struct ICalendarEvents;

impl ICalendarEvents {
    /// Counts what it cannot read instead of leaving it out silently. Tasks
    /// and journals are no events.
    pub fn list_all(calendars: &[ICalendar]) -> FeedContent {
        let mut content = FeedContent::default();
        for calendar in calendars {
            let reader = Reader::new(calendar);
            content.name = content.name.or_else(|| reader.find_text("X-WR-CALNAME"));
            for component in &calendar.components {
                if component.component_type != ICalendarComponentType::VEvent {
                    continue;
                }
                match reader.read(component) {
                    Some(event) => content.events.push(event),
                    None => content.unreadable_count += 1,
                }
            }
        }
        content
    }
}

/// A calendar and its time zones.
struct Reader<'a> {
    calendar: &'a ICalendar,
    time_zones: TzResolver<&'a str>,
    /// For times that do not name one.
    usual_time_zone: String,
}

/// A date, and a time on the clock of a place.
#[derive(Clone)]
struct Moment {
    date: Date,
    clock: Option<Clock>,
}

#[derive(Clone)]
struct Clock {
    local: DateTime,
    time_zone: String,
}

impl<'a> Reader<'a> {
    fn new(calendar: &'a ICalendar) -> Self {
        let mut reader = Self {
            calendar,
            time_zones: calendar.build_tz_resolver(),
            usual_time_zone: FLOATING.into(),
        };
        let named = reader.find_text("X-WR-TIMEZONE");
        if let Some(time_zone) = named.and_then(|name| reader.find_time_zone(&name)) {
            reader.usual_time_zone = time_zone;
        }
        reader
    }

    /// A property of the calendar itself.
    fn find_text(&self, name: &str) -> Option<String> {
        let entries = &self.calendar.components.first()?.entries;
        let entry = entries
            .iter()
            .find(|entry| entry.name.as_str().eq_ignore_ascii_case(name))?;
        let text = entry.values.first()?.as_text()?.trim();
        (!text.is_empty()).then(|| text.to_owned())
    }

    fn read(&self, component: &ICalendarComponent) -> Option<ServerEvent> {
        let start = self.find_moment(component, &ICalendarProperty::Dtstart)?;
        let time = self.read_time(component, &start)?;
        let replaced = component.property(&ICalendarProperty::RecurrenceId);
        let replaced_day = match replaced {
            // From this day on, all of them: this app cannot follow that.
            Some(entry) if entry.has_parameter(&ICalendarParameterName::Range) => return None,
            Some(entry) => Some(self.read_days(entry, &start)?.into_iter().next()?),
            None => None,
        };
        let text = |property| {
            let text = component.property(&property)?.values.first()?.as_text()?;
            let text = text.trim();
            (!text.is_empty()).then(|| text.to_owned())
        };
        Some(ServerEvent {
            uid: text(ICalendarProperty::Uid),
            replaced_day,
            content: EventContent {
                title: text(ICalendarProperty::Summary).unwrap_or_default(),
                place: text(ICalendarProperty::Location),
                recurrence: self.read_recurrence(component, &start, &time)?,
                time,
                excluded_days: self.read_excluded_days(component, &start)?,
            },
            is_cancelled: component.status() == Some(&ICalendarStatus::Cancelled),
        })
    }

    fn read_time(&self, component: &ICalendarComponent, start: &Moment) -> Option<EventTime> {
        let duration = component.property(&ICalendarProperty::Duration);
        let seconds = match duration.map(|entry| entry.values.first()) {
            Some(Some(ICalendarValue::Duration(duration))) => Some(duration.as_seconds()),
            Some(_) => return None,
            None => None,
        };
        let end = match component.property(&ICalendarProperty::Dtend) {
            Some(entry) => Some(self.read_moment(entry, 0)?),
            None => None,
        };
        let Some(Clock { local, time_zone }) = &start.clock else {
            let last_day = match (end, seconds) {
                // The day after the last one.
                (Some(end), _) => end.date.yesterday().ok()?,
                (None, Some(seconds)) => {
                    let end = add_seconds(start.date.at(0, 0, 0, 0), FLOATING, seconds)?;
                    end.date().yesterday().ok()?
                }
                (None, None) => start.date,
            };
            return Some(EventTime::AllDay {
                first_day: start.date,
                last_day: last_day.max(start.date),
            });
        };
        let end = match (end, seconds) {
            (Some(end), _) => to_place(end, time_zone)?,
            (None, Some(seconds)) => add_seconds(*local, time_zone, seconds)?,
            (None, None) => *local,
        };
        let end = end.max(*local);
        Some(EventTime::Timed {
            start: local.date(),
            start_time: local.time(),
            end: end.date(),
            end_time: end.time(),
            time_zone: time_zone.clone(),
        })
    }

    /// The outer `None` is for what cannot be read.
    #[allow(clippy::option_option)]
    fn read_recurrence(
        &self,
        component: &ICalendarComponent,
        start: &Moment,
        time: &EventTime,
    ) -> Option<Option<EventRecurrence>> {
        let mut rules = Vec::new();
        for entry in &component.entries {
            if entry.name == ICalendarProperty::Rrule {
                for value in &entry.values {
                    let ICalendarValue::RecurrenceRule(rule) = value else {
                        return None;
                    };
                    rules.push(rule);
                }
            }
        }
        let has_more_days = component.has_property(&ICalendarProperty::Rdate);
        let rule = match rules.as_slice() {
            [] if !has_more_days => return Some(None),
            [rule] if !has_more_days => rule,
            // No rhythm of this app has single further days.
            _ => {
                let recurrence = EventRecurrence {
                    rule: EventRule::Imported(FURTHER_DAYS.into()),
                    last_date: None,
                };
                return Some(Some(recurrence));
            }
        };
        let until = match &rule.until {
            Some(until) => Some(self.find_last_day(until, start)?),
            None => None,
        };
        let recurrence = ICalendarRuleConversion::to_recurrence(rule, time, until);
        Some(Some(recurrence))
    }

    /// The last day on which it may begin. On that day itself only if its
    /// time comes before the end.
    fn find_last_day(&self, until: &PartialDateTime, start: &Moment) -> Option<Date> {
        let until = self.convert(until, None)?;
        let Some(clock) = &start.clock else {
            return Some(until.date);
        };
        if until.clock.is_none() {
            return Some(until.date);
        }
        let until = to_place(until, &clock.time_zone)?;
        if until.time() < clock.local.time() {
            until.date().yesterday().ok()
        } else {
            Some(until.date())
        }
    }

    fn read_excluded_days(
        &self,
        component: &ICalendarComponent,
        start: &Moment,
    ) -> Option<BTreeSet<Date>> {
        let mut days = BTreeSet::new();
        for entry in &component.entries {
            if entry.name == ICalendarProperty::Exdate {
                days.extend(self.read_days(entry, start)?);
            }
        }
        (days.len() <= MAX_EXCLUDED_DAYS).then_some(days)
    }

    /// Days of a series, on the clock of the series.
    fn read_days(&self, entry: &ICalendarEntry, start: &Moment) -> Option<Vec<Date>> {
        let days = (0..entry.values.len()).map(|number| {
            let moment = self.read_moment(entry, number)?;
            match (&start.clock, &moment.clock) {
                (Some(clock), Some(_)) => Some(to_place(moment, &clock.time_zone)?.date()),
                _ => Some(moment.date),
            }
        });
        days.collect()
    }

    fn find_moment(
        &self,
        component: &ICalendarComponent,
        property: &ICalendarProperty,
    ) -> Option<Moment> {
        self.read_moment(component.property(property)?, 0)
    }

    fn read_moment(&self, entry: &ICalendarEntry, number: usize) -> Option<Moment> {
        let value = entry.values.get(number)?.as_partial_date_time()?;
        self.convert(value, entry.tz_id())
    }

    fn convert(&self, value: &PartialDateTime, time_zone: Option<&str>) -> Option<Moment> {
        let date = Date::new(
            i16::try_from(value.year?).ok()?,
            i8::try_from(value.month?).ok()?,
            i8::try_from(value.day?).ok()?,
        );
        let date = date.ok()?;
        let Some(hour) = value.hour else {
            return Some(Moment { date, clock: None });
        };
        // A leap second.
        let second = value.second.unwrap_or(0).min(59);
        let clock = Time::new(
            i8::try_from(hour).ok()?,
            i8::try_from(value.minute.unwrap_or(0)).ok()?,
            i8::try_from(second).ok()?,
            0,
        );
        let local = date.to_datetime(clock.ok()?);
        let time_zone = if value.tz_hour.is_some() {
            find_offset(value)?
        } else {
            let named = time_zone.and_then(|name| self.find_time_zone(name));
            named.unwrap_or_else(|| self.usual_time_zone.clone())
        };
        let clock = Some(Clock { local, time_zone });
        Some(Moment { date, clock })
    }

    /// The name every device knows, also for what Outlook calls it.
    fn find_time_zone(&self, name: &str) -> Option<String> {
        let resolved: Tz = self.time_zones.resolve(name)?;
        let name = resolved.name()?.into_owned();
        TimeZone::get(&name).is_ok().then_some(name)
    }
}

/// Only UTC is written like that. Anything else is a mistake.
fn find_offset(value: &PartialDateTime) -> Option<String> {
    let is_utc = value.tz_hour == Some(0) && matches!(value.tz_minute, None | Some(0));
    is_utc.then(|| "UTC".to_owned())
}

/// The same moment on the clock of another place. Without a time zone the
/// clock stays as it is.
fn to_place(moment: Moment, time_zone: &str) -> Option<DateTime> {
    let Some(clock) = moment.clock else {
        return Some(moment.date.at(0, 0, 0, 0));
    };
    if clock.time_zone == time_zone {
        return Some(clock.local);
    }
    if clock.time_zone == FLOATING || time_zone == FLOATING {
        return Some(clock.local);
    }
    let there = clock.local.in_tz(&clock.time_zone).ok()?;
    Some(there.in_tz(time_zone).ok()?.datetime())
}

fn add_seconds(local: DateTime, time_zone: &str, seconds: i64) -> Option<DateTime> {
    let duration = SignedDuration::from_secs(seconds);
    if time_zone == FLOATING {
        return local.checked_add(duration).ok();
    }
    let end = local.in_tz(time_zone).ok()?.checked_add(duration).ok()?;
    Some(end.datetime())
}

#[cfg(test)]
mod tests {
    use std::num::NonZeroU16;

    use jiff::civil::{Weekday, date, time};
    use mentalibra_core::task::{Recurrence, Rhythm};

    use super::*;
    use crate::i_calendar_codec::ICalendarCodec;

    #[test]
    fn only_utc_is_written_as_an_offset() {
        for (tz_hour, tz_minute, expected) in [
            (Some(0), Some(0), Some("UTC")),
            (Some(0), None, Some("UTC")),
            (Some(1), Some(0), None),
            (Some(0), Some(30), None),
        ] {
            let value = PartialDateTime {
                tz_hour,
                tz_minute,
                ..PartialDateTime::default()
            };
            assert_eq!(find_offset(&value).as_deref(), expected);
        }
    }

    const BERLIN: &str = "Europe/Berlin";

    fn read(lines: &str) -> FeedContent {
        let file = format!("BEGIN:VCALENDAR\n{}\nEND:VCALENDAR\n", lines.trim());
        ICalendarEvents::list_all(&ICalendarCodec::decode(file.as_bytes()).unwrap())
    }

    fn read_event(lines: &str) -> Option<ServerEvent> {
        let mut content = read(&format!("BEGIN:VEVENT\n{}\nEND:VEVENT", lines.trim()));
        let unreadable = usize::try_from(content.unreadable_count).unwrap();
        assert_eq!(content.events.len() + unreadable, 1);
        content.events.pop()
    }

    fn read_content(lines: &str) -> EventContent {
        read_event(lines).unwrap().content
    }

    fn read_time(lines: &str) -> Option<EventTime> {
        Some(read_event(lines)?.content.time)
    }

    const fn all_day(first_day: Date, last_day: Date) -> Option<EventTime> {
        Some(EventTime::AllDay {
            first_day,
            last_day,
        })
    }

    fn timed(start: DateTime, end: DateTime, time_zone: &str) -> Option<EventTime> {
        Some(EventTime::Timed {
            start: start.date(),
            start_time: start.time(),
            end: end.date(),
            end_time: end.time(),
            time_zone: time_zone.into(),
        })
    }

    /// Like the files of school holidays.
    #[test]
    fn reads_a_calendar_of_holidays() {
        let content = read(
            "PRODID:-//Example//Holidays//DE
X-WR-CALNAME: Schulferien
BEGIN:VEVENT
UID:winter-2027@example.org
DTSTAMP:20260101T000000Z
DTSTART;VALUE=DATE:20270201
DTEND;VALUE=DATE:20270206
SUMMARY:Winterferien\\, alle Schulen
LOCATION:
END:VEVENT
BEGIN:VTODO
UID:todo
SUMMARY:No event
END:VTODO
BEGIN:VEVENT
UID:broken
SUMMARY:Ohne Tag
END:VEVENT",
        );
        assert_eq!(content.name.as_deref(), Some("Schulferien"));
        assert_eq!(content.unreadable_count, 1);
        let expected = ServerEvent {
            uid: Some("winter-2027@example.org".into()),
            replaced_day: None,
            content: EventContent {
                title: "Winterferien, alle Schulen".into(),
                place: None,
                time: all_day(date(2027, 2, 1), date(2027, 2, 5)).unwrap(),
                recurrence: None,
                excluded_days: BTreeSet::new(),
            },
            is_cancelled: false,
        };
        assert_eq!(content.events, [expected]);
    }

    /// Like what Outlook writes for a club.
    #[test]
    fn reads_a_series_from_outlook() {
        let content = read(
            "X-WR-CALNAME:
BEGIN:VTIMEZONE
TZID:W. Europe Standard Time
BEGIN:STANDARD
DTSTART:16010101T030000
TZOFFSETFROM:+0200
TZOFFSETTO:+0100
RRULE:FREQ=YEARLY;INTERVAL=1;BYDAY=-1SU;BYMONTH=10
END:STANDARD
BEGIN:DAYLIGHT
DTSTART:16010101T020000
TZOFFSETFROM:+0100
TZOFFSETTO:+0200
RRULE:FREQ=YEARLY;INTERVAL=1;BYDAY=-1SU;BYMONTH=3
END:DAYLIGHT
END:VTIMEZONE
BEGIN:VEVENT
UID:training
SUMMARY:Training
LOCATION: Halle 3
RRULE:FREQ=WEEKLY;UNTIL=20270330T160000Z;INTERVAL=1;BYDAY=TU;WKST=MO
EXDATE;TZID=W. Europe Standard Time:20270112T180000,20270119T180000
EXDATE:20270125T233000Z
DTSTART;TZID=W. Europe Standard Time:20270105T180000
DTEND;TZID=W. Europe Standard Time:20270105T193000
END:VEVENT
BEGIN:VEVENT
UID:training
RECURRENCE-ID;TZID=W. Europe Standard Time:20270202T180000
STATUS:CANCELLED
DTSTART;TZID=W. Europe Standard Time:20270203T190000
END:VEVENT",
        );
        assert_eq!(content.name, None);
        let [series, replaced] = content.events.as_slice() else {
            panic!("two events");
        };
        let day = date(2027, 1, 5);
        assert_eq!(
            series.content,
            EventContent {
                title: "Training".into(),
                place: Some("Halle 3".into()),
                time: timed(day.at(18, 0, 0, 0), day.at(19, 30, 0, 0), BERLIN).unwrap(),
                recurrence: Some(EventRecurrence {
                    rule: EventRule::Rhythm(Recurrence {
                        start: day,
                        every: NonZeroU16::MIN,
                        rhythm: Rhythm::Weeks {
                            weekdays: vec![Weekday::Tuesday],
                        },
                    }),
                    last_date: Some(date(2027, 3, 30)),
                }),
                // The last one is after midnight in Berlin.
                excluded_days: [date(2027, 1, 12), date(2027, 1, 19), date(2027, 1, 26)].into(),
            }
        );
        assert_eq!(replaced.replaced_day, Some(date(2027, 2, 2)));
        assert_eq!(replaced.content.title, "");
        assert!(replaced.is_cancelled && !series.is_cancelled);
    }

    #[test]
    fn all_day_events_end_the_day_before() {
        let day = date(2027, 5, 1);
        for (rest, last_day) in [
            ("", day),
            ("DTEND;VALUE=DATE:20270501", day),
            ("DTEND;VALUE=DATE:20270502", day),
            ("DTEND;VALUE=DATE:20270504", date(2027, 5, 3)),
            ("DTEND;VALUE=DATE:20270401", day),
            ("DURATION:P1D", day),
            ("DURATION:P3D", date(2027, 5, 3)),
            ("DURATION:P1W", date(2027, 5, 7)),
        ] {
            let time = read_time(&format!("DTSTART;VALUE=DATE:20270501\n{rest}"));
            assert_eq!(time, all_day(day, last_day), "{rest}");
        }
    }

    #[test]
    fn times_end_on_the_clock_of_their_start() {
        let day = date(2027, 1, 5);
        let start = day.at(18, 0, 0, 0);
        for (rest, end) in [
            ("", start),
            (
                "DTEND;TZID=Europe/Berlin:20270105T193000",
                day.at(19, 30, 0, 0),
            ),
            ("DTEND:20270105T183000Z", day.at(19, 30, 0, 0)),
            (
                "DTEND;TZID=Europe/London:20270105T183000",
                day.at(19, 30, 0, 0),
            ),
            ("DTEND;TZID=Europe/Berlin:20270105T100000", start),
            ("DTEND;VALUE=DATE:20270106", date(2027, 1, 6).at(0, 0, 0, 0)),
            ("DURATION:PT1H30M", day.at(19, 30, 0, 0)),
            ("DURATION:-PT1H", start),
        ] {
            let time = read_time(&format!(
                "DTSTART;TZID=Europe/Berlin:20270105T180000\n{rest}"
            ));
            assert_eq!(time, timed(start, end, BERLIN), "{rest}");
        }
        // The clocks go forward in between.
        let night = date(2027, 3, 28);
        assert_eq!(
            read_time("DTSTART;TZID=Europe/Berlin:20270328T010000\nDURATION:PT2H"),
            timed(night.at(1, 0, 0, 0), night.at(4, 0, 0, 0), BERLIN)
        );
    }

    #[test]
    fn finds_the_time_zone_however_it_is_written() {
        let start = date(2027, 1, 5).at(18, 0, 0, 0);
        for (value, expected) in [
            (":20270105T180000Z", "UTC"),
            (":20270105T180000", FLOATING),
            (";TZID=America/New_York:20270105T180000", "America/New_York"),
            (
                ";TZID=Eastern Standard Time:20270105T180000",
                "America/New_York",
            ),
            (";TZID=Mars/Crater:20270105T180000", FLOATING),
        ] {
            let time = read_time(&format!("DTSTART{value}\nDURATION:PT0S"));
            assert_eq!(time, timed(start, start, expected), "{value}");
        }
        let floating = read_time("DTSTART:20270105T180000\nDURATION:PT1H\n");
        assert_eq!(
            floating,
            timed(start, date(2027, 1, 5).at(19, 0, 0, 0), FLOATING)
        );
        let converted = read_time("DTSTART:20270105T180000\nDTEND:20270105T190000Z\n");
        assert_eq!(converted, floating);
    }

    #[test]
    fn a_calendar_may_name_one_time_zone_for_all() {
        for (named, expected) in [(BERLIN, BERLIN), ("Nowhere", FLOATING)] {
            let content = read(&format!(
                "X-WR-TIMEZONE:{named}\nBEGIN:VEVENT\nDTSTART:20270105T180000\nEND:VEVENT"
            ));
            let start = date(2027, 1, 5).at(18, 0, 0, 0);
            let time = content.events[0].content.time.clone();
            assert_eq!(Some(time), timed(start, start, expected));
        }
    }

    #[test]
    fn a_series_ends_on_its_last_day() {
        let berlin = "DTSTART;TZID=Europe/Berlin:20270105T180000";
        for (start, until, expected) in [
            ("DTSTART;VALUE=DATE:20270105", "20270202", date(2027, 2, 2)),
            (
                "DTSTART;VALUE=DATE:20270105",
                "20270202T000000Z",
                date(2027, 2, 2),
            ),
            (berlin, "20270202", date(2027, 2, 2)),
            (berlin, "20270202T170000Z", date(2027, 2, 2)),
            (berlin, "20270202T165959Z", date(2027, 2, 1)),
            (berlin, "20270201T233000Z", date(2027, 2, 1)),
        ] {
            let content = read_content(&format!("{start}\nRRULE:FREQ=DAILY;UNTIL={until}"));
            let last_date = content.recurrence.unwrap().last_date;
            assert_eq!(last_date, Some(expected), "{start} {until}");
        }
    }

    #[test]
    fn single_further_days_are_kept_as_unknown() {
        let start = "DTSTART;VALUE=DATE:20270105";
        for rest in [
            "RDATE;VALUE=DATE:20270107",
            "RRULE:FREQ=DAILY\nRDATE;VALUE=DATE:20270107",
            "RRULE:FREQ=DAILY\nRRULE:FREQ=WEEKLY",
        ] {
            let content = read_content(&format!("{start}\n{rest}"));
            let expected = EventRecurrence {
                rule: EventRule::Imported("RDATE".into()),
                last_date: None,
            };
            assert_eq!(content.recurrence, Some(expected), "{rest}");
        }
    }

    #[test]
    fn excluded_days_are_limited() {
        let read = |count: usize| {
            let days: Vec<_> = (0..count)
                .map(|number| {
                    let days = SignedDuration::from_hours(24 * i64::try_from(number).unwrap());
                    let day = date(2027, 1, 5).checked_add(days).unwrap();
                    day.strftime("%Y%m%d").to_string()
                })
                .collect();
            let days = days.join(",");
            read_event(&format!(
                "DTSTART;VALUE=DATE:20270105\nRRULE:FREQ=DAILY\nEXDATE;VALUE=DATE:{days}"
            ))
        };
        assert_eq!(read(1_000).unwrap().content.excluded_days.len(), 1_000);
        assert_eq!(read(1_001), None);
    }

    #[test]
    fn what_makes_no_sense_is_counted_and_never_crashes() {
        let day = "DTSTART;VALUE=DATE:20270105";
        let clock = "DTSTART;TZID=Europe/Berlin:20270105T180000";
        for event in [
            "SUMMARY:No start".to_owned(),
            "DTSTART;VALUE=DATE:20270230".into(),
            "DTSTART:20270105T250000Z".into(),
            "DTSTART:20270105T186100Z".into(),
            "DTSTART:tomorrow".into(),
            format!("{day}\nDTEND:later"),
            format!("{day}\nDURATION:long"),
            format!("{day}\nRRULE:FREQ=SOMETIMES"),
            format!("{day}\nEXDATE:never"),
            format!("{day}\nRECURRENCE-ID:never"),
            format!("{day}\nRECURRENCE-ID;RANGE=THISANDFUTURE;VALUE=DATE:20270105"),
            format!("{day}\nDURATION:P4000000000D"),
            format!("{clock}\nDURATION:P4000000000D"),
            "DTSTART:20270105T180000\nDURATION:P4000000000D".into(),
            "DTSTART;VALUE=DATE:99991231\nDURATION:P4000000000W".into(),
        ] {
            assert_eq!(read_event(&event), None, "{event}");
        }
        let leap_second = read_time("DTSTART:20161231T235960Z").unwrap();
        let EventTime::Timed { start_time, .. } = leap_second else {
            panic!("a time");
        };
        assert_eq!(start_time, time(23, 59, 59, 0));
    }
}
