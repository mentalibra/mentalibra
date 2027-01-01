//! Data types of an event: plain data without behaviour.

use std::collections::BTreeSet;

use jiff::civil::{Date, Time};
use serde::{Deserialize, Serialize};

use crate::{
    event_draft::EventEntry,
    household::{BusyId, EventId, FeedId, MemberId, Timestamp},
    task::Recurrence,
};

/// Something that takes place. Who may see it follows from the area it is
/// kept in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Event {
    pub event_id: EventId,
    pub source: EventSource,
    pub title: String,
    pub place: Option<String>,
    /// The first time, if it comes back.
    pub time: EventTime,
    pub recurrence: Option<EventRecurrence>,
    /// Days on which it does not take place although the rhythm says so.
    pub excluded_days: BTreeSet<Date>,
    /// The day of a series it takes the place of, if it does.
    pub series: Option<SeriesLink>,
    /// The first series, and from which day on this event goes on for it.
    pub continues: Option<SeriesLink>,
    /// Whom it is about: members and cared-for persons.
    pub person_ids: BTreeSet<MemberId>,
    /// The block that tells the others I am busy. Only the event knows of
    /// it, never the other way round.
    pub busy_id: Option<BusyId>,
    /// What the block says about why. `BusyOnly` without one.
    pub busy_reason: BusyReason,
    pub created_at: Timestamp,
    /// Set while the event is in the trash.
    pub trashed_at: Option<Timestamp>,
}

/// A day of an event that comes back.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SeriesLink {
    pub event_id: EventId,
    pub day: Date,
}

/// What a series and all that continue it have in common. It is kept only with
/// the first one, so that whatever another device decides meanwhile also
/// counts for the later ones.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SeriesPlan {
    /// The first series.
    pub event_id: EventId,
    /// From each of these days on, another event goes on, or nothing.
    pub split_days: BTreeSet<Date>,
    pub excluded_days: BTreeSet<Date>,
}

/// Where an event comes from. Only those of Mentalibra can be changed here.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EventSource {
    Mentalibra,
    Feed(FeedId),
    /// Written by a newer app.
    Unknown,
}

/// What another calendar says about an event.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EventContent {
    pub title: String,
    pub place: Option<String>,
    pub time: EventTime,
    pub recurrence: Option<EventRecurrence>,
    pub excluded_days: BTreeSet<Date>,
}

/// From when to when.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind")]
pub enum EventTime {
    /// Whole days, wherever you are.
    AllDay { first_day: Date, last_day: Date },
    /// On the wall clock of a place.
    Timed {
        start: Date,
        start_time: Time,
        end: Date,
        end_time: Time,
        /// IANA name, for example `Europe/Berlin`.
        time_zone: String,
    },
}

/// How an event comes back.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EventRecurrence {
    pub rule: EventRule,
    /// Missing if it goes on.
    pub last_date: Option<Date>,
}

/// On which days an event comes back.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EventRule {
    /// Counted from the first day of the event.
    Rhythm(Recurrence),
    /// Written by another calendar in a way this app cannot follow.
    Imported(String),
}

/// What the others may know of why I am busy.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "value")]
pub enum BusyReason {
    /// Nothing.
    BusyOnly,
    Category(BusyCategory),
    Title,
}

/// What kind of event keeps somebody busy.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum BusyCategory {
    Work,
    Doctor,
    Sport,
    Travel,
    Meeting,
    /// Written by a newer app.
    Unknown,
}

/// Why a member is busy, as the others see it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", content = "value")]
pub enum BusyLabel {
    Category(BusyCategory),
    /// The title of the event.
    Text(String),
}

/// That a member is busy, and why only if they want to tell.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BusyBlock {
    pub busy_id: BusyId,
    pub member_id: MemberId,
    pub time: BusyTime,
    pub label: Option<BusyLabel>,
}

/// Days in a row, both ends included.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DateRange {
    pub first_day: Date,
    pub last_day: Date,
}

/// Something in the calendar, on the clock of this device.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CalendarEntry {
    pub subject: CalendarSubject,
    pub first_day: Date,
    /// An event until midnight does not touch the next day.
    pub last_day: Date,
    /// Missing for whole days.
    pub hours: Option<CalendarHours>,
}

/// From when to when, on the clock of this device.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CalendarHours {
    pub start: Time,
    pub end: Time,
}

/// What a calendar entry is about.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CalendarSubject {
    Event(Box<EventOccurrence>),
    Busy {
        member_id: MemberId,
        label: Option<BusyLabel>,
    },
}

/// An event on one of its days.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EventOccurrence {
    pub entry: EventEntry,
    /// This time, not the first one.
    pub time: EventTime,
    /// It comes back in a way this app cannot follow. Only the first time
    /// shows.
    pub has_unknown_days: bool,
}

/// That a member is busy, once.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BusyOccurrence {
    pub member_id: MemberId,
    pub time: SingleBusyTime,
    pub label: Option<BusyLabel>,
}

/// When somebody is busy once.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SingleBusyTime {
    Event(EventTime),
    Span { from: Timestamp, until: Timestamp },
}

/// When somebody is busy. Only a rhythm needs the time zone, which could tell
/// of a journey: without it the block would be an hour off after a clock
/// change.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BusyTime {
    Days {
        first_day: Date,
        last_day: Date,
    },
    Span {
        from: Timestamp,
        until: Timestamp,
    },
    Recurring {
        time: EventTime,
        recurrence: EventRecurrence,
        excluded_days: BTreeSet<Date>,
    },
}

#[cfg(test)]
pub(crate) mod test_data {
    use std::num::NonZeroU16;

    use jiff::civil::{Weekday, date, time};

    use super::*;
    use crate::task::Rhythm;

    /// A Tuesday.
    pub const DAY: Date = date(2027, 1, 5);

    /// From three to four in the afternoon.
    pub fn afternoon(day: Date) -> EventTime {
        EventTime::Timed {
            start: day,
            start_time: time(15, 0, 0, 0),
            end: day,
            end_time: time(16, 0, 0, 0),
            time_zone: "Europe/Berlin".into(),
        }
    }

    pub fn whole_days(first_day: Date, last_day: Date) -> EventTime {
        EventTime::AllDay {
            first_day,
            last_day,
        }
    }

    /// Every Tuesday from [`DAY`] on.
    pub fn every_tuesday(last_date: Option<Date>) -> EventRecurrence {
        EventRecurrence {
            rule: EventRule::Rhythm(Recurrence {
                start: DAY,
                every: NonZeroU16::MIN,
                rhythm: Rhythm::Weeks {
                    weekdays: vec![Weekday::Tuesday],
                },
            }),
            last_date,
        }
    }

    /// Everything an event can have, except the trash.
    pub fn full_event() -> Event {
        Event {
            event_id: EventId::from_bytes([1; 16]),
            source: EventSource::Mentalibra,
            title: "Gymnastics".into(),
            place: Some("Gym".into()),
            time: afternoon(DAY),
            recurrence: Some(every_tuesday(Some(date(2027, 6, 29)))),
            excluded_days: BTreeSet::from([date(2027, 1, 12)]),
            series: Some(SeriesLink {
                event_id: EventId::from_bytes([0x5e; 16]),
                day: date(2027, 1, 6),
            }),
            continues: None,
            person_ids: BTreeSet::from([MemberId::from_bytes([3; 16])]),
            busy_id: Some(BusyId::from_bytes([9; 16])),
            busy_reason: BusyReason::BusyOnly,
            created_at: Timestamp { unix_millis: 7 },
            trashed_at: None,
        }
    }

    /// An event with nothing but a title and a time.
    pub fn plain_event() -> Event {
        Event {
            place: None,
            recurrence: None,
            excluded_days: BTreeSet::new(),
            series: None,
            continues: None,
            person_ids: BTreeSet::new(),
            busy_id: None,
            ..full_event()
        }
    }
}
