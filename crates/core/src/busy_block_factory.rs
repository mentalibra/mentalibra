//! Creating the block that says somebody is busy.

use crate::{
    event::{
        BusyBlock, BusyLabel, BusyReason, BusyTime, Event, EventRecurrence, EventRule, EventTime,
    },
    event_draft::{EventEntry, EventVisibility},
    household::MemberId,
    task::DueTime,
    time_zone_conversion::TimeZoneConversion,
};

/// The only place that turns an event into what the others may know of it.
/// What is not taken over here cannot leak.
#[derive(Debug)]
pub struct BusyBlockFactory;

impl BusyBlockFactory {
    /// `None` unless the others are to know that I am busy.
    pub fn create(entry: &EventEntry, me: MemberId) -> Option<BusyBlock> {
        let EventEntry { event, visibility } = entry;
        if *visibility != EventVisibility::BusyOnly || event.trashed_at.is_some() {
            return None;
        }
        Some(BusyBlock {
            busy_id: event.busy_id?,
            member_id: me,
            time: Self::create_time(event),
            label: create_label(event),
        })
    }

    /// When the event keeps me busy.
    pub(crate) fn create_time(event: &Event) -> BusyTime {
        // The rule of another calendar can say more than when I am busy, and this
        // app shows only the first time of it anyway.
        if let Some(
            recurrence @ EventRecurrence {
                rule: EventRule::Rhythm(_),
                ..
            },
        ) = &event.recurrence
        {
            return BusyTime::Recurring {
                time: event.time.clone(),
                recurrence: recurrence.clone(),
                excluded_days: event.excluded_days.clone(),
            };
        }
        match &event.time {
            EventTime::AllDay {
                first_day,
                last_day,
            } => BusyTime::Days {
                first_day: *first_day,
                last_day: *last_day,
            },
            EventTime::Timed {
                start,
                start_time,
                end,
                end_time,
                time_zone,
            } => {
                let at = |date, time| {
                    let time_zone = time_zone.clone();
                    TimeZoneConversion::to_timestamp(date, &DueTime { time, time_zone })
                };
                match (at(*start, *start_time), at(*end, *end_time)) {
                    (Ok(from), Ok(until)) => BusyTime::Span {
                        from,
                        // An hour skipped by a clock change can turn both around.
                        until: until.max(from),
                    },
                    // Better busy for whole days than not at all.
                    _ => BusyTime::Days {
                        first_day: *start,
                        last_day: *end,
                    },
                }
            }
        }
    }
}

fn create_label(event: &Event) -> Option<BusyLabel> {
    match event.busy_reason {
        BusyReason::BusyOnly => None,
        BusyReason::Category(category) => Some(BusyLabel::Category(category)),
        BusyReason::Title => Some(BusyLabel::Text(event.title.clone())),
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use jiff::civil::{date, time};

    use super::*;
    use crate::{
        event::{BusyCategory, test_data::*},
        household::{EventId, Timestamp},
    };

    const ME: MemberId = MemberId::from_bytes([1; 16]);

    fn create(event: &Event, visibility: EventVisibility) -> Option<BusyBlock> {
        let entry = EventEntry {
            event: event.clone(),
            visibility,
        };
        BusyBlockFactory::create(&entry, ME)
    }

    fn time_of(time: EventTime) -> BusyTime {
        let event = Event {
            time,
            recurrence: None,
            ..full_event()
        };
        create(&event, EventVisibility::BusyOnly).unwrap().time
    }

    #[test]
    fn events_at_the_same_time_look_the_same() {
        let event = full_event();
        let other = Event {
            event_id: EventId::from_bytes([2; 16]),
            title: "Doctor".into(),
            place: None,
            person_ids: BTreeSet::new(),
            created_at: Timestamp { unix_millis: 99 },
            ..event.clone()
        };
        for recurrence in [None, event.recurrence.clone()] {
            let [one, other] = [&event, &other].map(|event| {
                let recurrence = recurrence.clone();
                let event = Event {
                    recurrence,
                    ..event.clone()
                };
                create(&event, EventVisibility::BusyOnly)
            });
            assert!(one.is_some());
            assert_eq!(one, other);
        }
    }

    #[test]
    fn only_the_chosen_reason_is_told() {
        let doctor = BusyReason::Category(BusyCategory::Doctor);
        for (busy_reason, expected) in [
            (BusyReason::BusyOnly, None),
            (doctor, Some(BusyLabel::Category(BusyCategory::Doctor))),
            (
                BusyReason::Title,
                Some(BusyLabel::Text("Gymnastics".into())),
            ),
        ] {
            let event = Event {
                busy_reason,
                ..full_event()
            };
            let block = create(&event, EventVisibility::BusyOnly).unwrap();
            assert_eq!(block.label, expected);
        }
    }

    #[test]
    fn only_busy_only_events_outside_the_trash_have_a_block() {
        let event = full_event();
        let block = create(&event, EventVisibility::BusyOnly).unwrap();
        assert_eq!((Some(block.busy_id), block.member_id), (event.busy_id, ME));
        assert_eq!(create(&event, EventVisibility::Shared), None);
        assert_eq!(create(&event, EventVisibility::Private), None);
        let trashed = Event {
            trashed_at: Some(Timestamp { unix_millis: 5 }),
            ..event
        };
        assert_eq!(create(&trashed, EventVisibility::BusyOnly), None);
    }

    #[test]
    fn a_single_time_does_not_tell_the_place() {
        // 2027-01-05T14:00Z and an hour later.
        let from = Timestamp {
            unix_millis: 1_799_157_600_000,
        };
        let until = Timestamp {
            unix_millis: from.unix_millis + 3_600_000,
        };
        assert_eq!(time_of(afternoon(DAY)), BusyTime::Span { from, until });
        let last_day = date(2027, 1, 7);
        let days = BusyTime::Days {
            first_day: DAY,
            last_day,
        };
        assert_eq!(time_of(whole_days(DAY, last_day)), days);
    }

    #[test]
    fn a_time_that_cannot_be_converted_makes_me_busy_all_day() {
        let EventTime::Timed {
            start_time,
            end_time,
            ..
        } = afternoon(DAY)
        else {
            unreachable!()
        };
        let time = EventTime::Timed {
            start: DAY,
            start_time,
            end: date(2027, 1, 6),
            end_time,
            time_zone: "Europe/Entenhausen".into(),
        };
        let days = BusyTime::Days {
            first_day: DAY,
            last_day: date(2027, 1, 6),
        };
        assert_eq!(time_of(time), days);
    }

    #[test]
    fn a_rhythm_keeps_what_it_needs_to_be_right() {
        let event = full_event();
        let block = create(&event, EventVisibility::BusyOnly).unwrap();
        let expected = BusyTime::Recurring {
            time: event.time,
            recurrence: event.recurrence.unwrap(),
            excluded_days: event.excluded_days,
        };
        assert_eq!(block.time, expected);
    }

    #[test]
    fn the_rule_of_another_calendar_stays_with_me() {
        let event = Event {
            recurrence: Some(EventRecurrence {
                rule: EventRule::Imported("FREQ=SECRET".into()),
                last_date: None,
            }),
            ..full_event()
        };
        let block = create(&event, EventVisibility::BusyOnly).unwrap();
        assert_eq!(block.time, time_of(event.time));
    }

    #[test]
    fn a_time_skipped_by_a_clock_change_never_ends_before_it_starts() {
        let day = date(2027, 3, 28);
        let block = time_of(EventTime::Timed {
            start: day,
            start_time: time(2, 50, 0, 0),
            end: day,
            end_time: time(3, 10, 0, 0),
            time_zone: "Europe/Berlin".into(),
        });
        // 03:50 in summer time.
        let at = Timestamp {
            unix_millis: 1_806_198_600_000,
        };
        assert_eq!(
            block,
            BusyTime::Span {
                from: at,
                until: at
            }
        );
    }
}
