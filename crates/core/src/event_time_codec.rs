//! The stored form of when something takes place.

use std::{collections::BTreeSet, num::NonZeroU16};

use jiff::civil::{Date, DateTime, Weekday};
use serde::{Deserialize, Serialize, de::DeserializeOwned};

use crate::{
    event::{BusyTime, EventRecurrence, EventRule, EventTime},
    event_schedule_factory::start_of,
    household::Timestamp,
    task::{Recurrence, Rhythm},
};

/// Writes begin, end and rhythm as one JSON text. They make sense only
/// together, so that two devices must not mix them. Whatever this app does
/// not know in it makes all of it unreadable: half of it would be wrong.
#[derive(Debug)]
pub(crate) struct EventTimeCodec;

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct StoredEventTime {
    time: StoredTime,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    recurrence: Option<StoredRecurrence>,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
enum StoredTime {
    Days {
        first_day: Date,
        last_day: Date,
    },
    Clock {
        start: DateTime,
        end: DateTime,
        time_zone: String,
    },
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct StoredRecurrence {
    rule: StoredRule,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    last_date: Option<Date>,
    /// Only if it is not the first day.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    counted_from: Option<Date>,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
enum StoredRule {
    Days {
        every: NonZeroU16,
    },
    Weeks {
        every: NonZeroU16,
        /// 1 for Monday.
        weekdays: Vec<i8>,
    },
    Months {
        every: NonZeroU16,
    },
    Years {
        every: NonZeroU16,
    },
    Imported(String),
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
enum StoredBusyTime {
    Days { first_day: Date, last_day: Date },
    Span { from: i64, until: i64 },
    Recurring(StoredEventTime),
}

impl EventTimeCodec {
    pub fn encode(time: &EventTime, recurrence: Option<&EventRecurrence>) -> String {
        to_json(&encode_event_time(time, recurrence))
    }

    pub fn decode(text: &str) -> Option<(EventTime, Option<EventRecurrence>)> {
        decode_event_time(from_json(text)?)
    }

    /// Without the excluded days.
    pub fn encode_busy(time: &BusyTime) -> String {
        to_json(&match time {
            BusyTime::Days {
                first_day,
                last_day,
            } => StoredBusyTime::Days {
                first_day: *first_day,
                last_day: *last_day,
            },
            BusyTime::Span { from, until } => StoredBusyTime::Span {
                from: from.unix_millis,
                until: until.unix_millis,
            },
            BusyTime::Recurring {
                time, recurrence, ..
            } => StoredBusyTime::Recurring(encode_event_time(time, Some(recurrence))),
        })
    }

    pub fn decode_busy(text: &str, excluded_days: BTreeSet<Date>) -> Option<BusyTime> {
        Some(match from_json(text)? {
            StoredBusyTime::Days {
                first_day,
                last_day,
            } => BusyTime::Days {
                first_day,
                last_day,
            },
            StoredBusyTime::Span { from, until } => BusyTime::Span {
                from: Timestamp { unix_millis: from },
                until: Timestamp { unix_millis: until },
            },
            StoredBusyTime::Recurring(stored) => {
                let (time, recurrence) = decode_event_time(stored)?;
                BusyTime::Recurring {
                    time,
                    recurrence: recurrence?,
                    excluded_days,
                }
            }
        })
    }
}

pub(crate) fn to_json(value: &impl Serialize) -> String {
    serde_json::to_string(value).expect("plain data can always be written")
}

pub(crate) fn from_json<T: DeserializeOwned>(text: &str) -> Option<T> {
    serde_json::from_str(text).ok()
}

fn encode_event_time(time: &EventTime, recurrence: Option<&EventRecurrence>) -> StoredEventTime {
    StoredEventTime {
        time: match time.clone() {
            EventTime::AllDay {
                first_day,
                last_day,
            } => StoredTime::Days {
                first_day,
                last_day,
            },
            EventTime::Timed {
                start,
                start_time,
                end,
                end_time,
                time_zone,
            } => StoredTime::Clock {
                start: start.to_datetime(start_time),
                end: end.to_datetime(end_time),
                time_zone,
            },
        },
        recurrence: recurrence.map(|recurrence| StoredRecurrence {
            rule: encode_rule(&recurrence.rule),
            last_date: recurrence.last_date,
            counted_from: match &recurrence.rule {
                EventRule::Rhythm(rhythm) => Some(rhythm.start),
                EventRule::Imported(_) => None,
            }
            .filter(|start| *start != start_of(time)),
        }),
    }
}

fn encode_rule(rule: &EventRule) -> StoredRule {
    match rule {
        EventRule::Rhythm(Recurrence { every, rhythm, .. }) => {
            let every = *every;
            match rhythm {
                Rhythm::Days => StoredRule::Days { every },
                Rhythm::Weeks { weekdays } => StoredRule::Weeks {
                    every,
                    weekdays: weekdays
                        .iter()
                        .map(|day| day.to_monday_one_offset())
                        .collect(),
                },
                Rhythm::Months => StoredRule::Months { every },
                Rhythm::Years => StoredRule::Years { every },
            }
        }
        EventRule::Imported(text) => StoredRule::Imported(text.clone()),
    }
}

fn decode_event_time(stored: StoredEventTime) -> Option<(EventTime, Option<EventRecurrence>)> {
    let time = match stored.time {
        StoredTime::Days {
            first_day,
            last_day,
        } => EventTime::AllDay {
            first_day,
            last_day,
        },
        StoredTime::Clock {
            start,
            end,
            time_zone,
        } => EventTime::Timed {
            start: start.date(),
            start_time: start.time(),
            end: end.date(),
            end_time: end.time(),
            time_zone,
        },
    };
    let recurrence = match stored.recurrence {
        Some(StoredRecurrence {
            rule,
            last_date,
            counted_from,
        }) => Some(EventRecurrence {
            rule: decode_rule(rule, counted_from.unwrap_or_else(|| start_of(&time)))?,
            last_date,
        }),
        None => None,
    };
    Some((time, recurrence))
}

fn decode_rule(rule: StoredRule, start: Date) -> Option<EventRule> {
    let (every, rhythm) = match rule {
        StoredRule::Days { every } => (every, Rhythm::Days),
        StoredRule::Weeks { every, weekdays } => {
            let weekdays = weekdays.into_iter();
            let weekdays: Result<Vec<_>, _> =
                weekdays.map(Weekday::from_monday_one_offset).collect();
            let mut weekdays = weekdays.ok().filter(|weekdays| !weekdays.is_empty())?;
            // Another device can write one as often as it likes.
            let mut known = Vec::new();
            weekdays.retain(|weekday| {
                let is_new = !known.contains(weekday);
                known.extend(is_new.then_some(*weekday));
                is_new
            });
            (every, Rhythm::Weeks { weekdays })
        }
        StoredRule::Months { every } => (every, Rhythm::Months),
        StoredRule::Years { every } => (every, Rhythm::Years),
        StoredRule::Imported(text) => return Some(EventRule::Imported(text)),
    };
    Some(EventRule::Rhythm(Recurrence {
        start,
        every,
        rhythm,
    }))
}

#[cfg(test)]
mod tests {
    use jiff::civil::date;

    use super::*;
    use crate::event::test_data::*;

    fn rhythm(rhythm: Rhythm) -> EventRecurrence {
        EventRecurrence {
            rule: EventRule::Rhythm(Recurrence {
                start: DAY,
                every: NonZeroU16::new(2).unwrap(),
                rhythm,
            }),
            last_date: None,
        }
    }

    #[test]
    fn every_time_and_rule_comes_back() {
        let imported = EventRecurrence {
            rule: EventRule::Imported("FREQ=HOURLY".into()),
            last_date: None,
        };
        for time in [afternoon(DAY), whole_days(DAY, date(2027, 1, 7))] {
            for recurrence in [
                None,
                Some(every_tuesday(Some(date(2027, 6, 29)))),
                Some(rhythm(Rhythm::Days)),
                Some(rhythm(Rhythm::Months)),
                Some(rhythm(Rhythm::Years)),
                Some(imported.clone()),
            ] {
                let text = EventTimeCodec::encode(&time, recurrence.as_ref());
                let decoded = EventTimeCodec::decode(&text);
                assert_eq!(decoded, Some((time.clone(), recurrence.clone())), "{text}");
                let Some(recurrence) = recurrence else {
                    continue;
                };
                let excluded_days = BTreeSet::from([DAY]);
                let busy = BusyTime::Recurring {
                    time: time.clone(),
                    recurrence,
                    excluded_days: excluded_days.clone(),
                };
                let text = EventTimeCodec::encode_busy(&busy);
                assert_eq!(
                    EventTimeCodec::decode_busy(&text, excluded_days),
                    Some(busy)
                );
            }
        }
    }

    #[test]
    fn the_stored_form_never_changes() {
        // Other devices have it on their disks.
        let text = EventTimeCodec::encode(&afternoon(DAY), Some(&every_tuesday(Some(DAY))));
        assert_eq!(
            text,
            r#"{"time":{"clock":{"start":"2027-01-05T15:00:00","end":"2027-01-05T16:00:00","time_zone":"Europe/Berlin"}},"recurrence":{"rule":{"weeks":{"every":1,"weekdays":[2]}},"last_date":"2027-01-05"}}"#
        );
        let days = EventTimeCodec::encode(&whole_days(DAY, DAY), None);
        assert_eq!(
            days,
            r#"{"time":{"days":{"first_day":"2027-01-05","last_day":"2027-01-05"}}}"#
        );
        let at = |unix_millis| Timestamp { unix_millis };
        let days = BusyTime::Days {
            first_day: DAY,
            last_day: DAY,
        };
        let span = BusyTime::Span {
            from: at(5),
            until: at(6),
        };
        for (time, text) in [
            (
                days,
                r#"{"days":{"first_day":"2027-01-05","last_day":"2027-01-05"}}"#,
            ),
            (span, r#"{"span":{"from":5,"until":6}}"#),
        ] {
            assert_eq!(EventTimeCodec::encode_busy(&time), text);
            let decoded = EventTimeCodec::decode_busy(text, BTreeSet::new());
            assert_eq!(decoded, Some(time));
        }
    }

    #[test]
    fn what_a_newer_or_hostile_app_wrote_is_not_guessed() {
        let with = |time: &str, more: &str| format!(r#"{{"time":{{{time}}}{more}}}"#);
        let days = r#""days":{"first_day":"2027-01-05","last_day":"2027-01-05"}"#;
        assert!(EventTimeCodec::decode(&with(days, "")).is_some());
        let recurring = |rule: &str| with(days, &format!(r#","recurrence":{{"rule":{rule}}}"#));
        assert!(EventTimeCodec::decode(&recurring(r#"{"days":{"every":1}}"#)).is_some());
        for text in [
            String::new(),
            with(days, r#","moon":true"#),
            with(r#""moons":{}"#, ""),
            with(&days.replace('}', r#","moon":1}"#), ""),
            with(&days.replace("01-05", "02-30"), ""),
            recurring(r#"{"days":{"every":0}}"#),
            recurring(r#"{"moons":{"every":1}}"#),
            recurring(r#"{"weeks":{"every":1,"weekdays":[]}}"#),
            recurring(r#"{"weeks":{"every":1,"weekdays":[8]}}"#),
        ] {
            assert_eq!(EventTimeCodec::decode(&text), None, "{text}");
        }
        let once = format!(r#"{{"recurring":{}}}"#, with(days, ""));
        assert_eq!(EventTimeCodec::decode_busy(&once, BTreeSet::new()), None);
    }

    #[test]
    fn a_weekday_counts_once() {
        let text = EventTimeCodec::encode(
            &afternoon(DAY),
            Some(&rhythm(Rhythm::Weeks {
                weekdays: vec![Weekday::Tuesday, Weekday::Monday, Weekday::Tuesday],
            })),
        );
        let (_, recurrence) = EventTimeCodec::decode(&text).unwrap();
        let expected = rhythm(Rhythm::Weeks {
            weekdays: vec![Weekday::Tuesday, Weekday::Monday],
        });
        assert_eq!(recurrence, Some(expected));
    }

    #[test]
    fn a_rhythm_that_is_counted_from_an_earlier_day_says_so() {
        let last = date(2027, 1, 31);
        let february = afternoon(date(2027, 2, 28));
        let recurrence = |start| EventRecurrence {
            rule: EventRule::Rhythm(Recurrence {
                start,
                every: NonZeroU16::MIN,
                rhythm: Rhythm::Months,
            }),
            last_date: None,
        };
        let earlier = EventTimeCodec::encode(&february, Some(&recurrence(last)));
        assert!(earlier.contains(r#""counted_from":"2027-01-31""#));
        let decoded = EventTimeCodec::decode(&earlier);
        assert_eq!(decoded, Some((february.clone(), Some(recurrence(last)))));
        let usual = recurrence(date(2027, 2, 28));
        let usual = EventTimeCodec::encode(&february, Some(&usual));
        assert!(!usual.contains("counted_from"));
    }
}
