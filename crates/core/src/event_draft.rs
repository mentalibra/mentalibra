//! What the user typed about an event: plain data without behaviour.

use std::collections::BTreeSet;

use jiff::civil::Date;
use serde::{Deserialize, Serialize};

use crate::{
    event::{BusyReason, Event, EventTime, SeriesPlan},
    household::MemberId,
    task_draft::RhythmDraft,
};

/// What the others in the household see of an event.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum EventVisibility {
    /// Everything.
    Shared,
    /// That I am busy, and when.
    BusyOnly,
    /// Nothing.
    Private,
}

/// An event as it was typed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EventDraft {
    pub title: String,
    pub place: Option<String>,
    pub time: EventTime,
    pub rhythm: Option<EventRhythmDraft>,
    pub person_ids: BTreeSet<MemberId>,
    pub visibility: EventVisibility,
    /// `BusyOnly` unless the others see that I am busy.
    pub busy_reason: BusyReason,
}

/// How an event comes back.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EventRhythmDraft {
    pub rhythm: RhythmDraft,
    /// Missing if it goes on.
    pub last_date: Option<Date>,
}

/// What was changed about an event on its form.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EventEdit {
    /// As the form showed it. Only what differs from it is changed.
    pub before: EventDraft,
    pub after: EventDraft,
}

/// Why an event cannot be saved with this input.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum EventProblem {
    TitleMissing,
    TitleTooLong,
    PlaceTooLong,
    EndBeforeStart,
    /// A weekly rhythm without a weekday.
    NoWeekday,
    /// Every zero or far too many days, weeks, months or years.
    EveryOutOfRange,
    LastDateBeforeStart,
    /// Another event goes on for the series before that last date.
    SeriesGoesOn,
    /// It lasts too many days to come back.
    TooLongToRepeat,
    /// The date would be after the last one the calendar knows.
    DateOutOfRange,
}

/// An event and what the others see of it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EventEntry {
    pub event: Event,
    pub visibility: EventVisibility,
}

/// Why a change is not made.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EventEditProblem {
    Invalid(EventProblem),
    /// The event is no longer as the form showed it.
    OutOfDate,
}

/// An event as it is stored, and what belongs to the same series.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SeriesEntries {
    pub section: EventEntry,
    pub plan: SeriesPlan,
    /// All that go on for the first one from some day on, also this one.
    pub further_sections: Vec<EventEntry>,
    /// Every event that takes the place of a day, whichever section that is in.
    pub changed_days: Vec<EventEntry>,
}

/// What is to be saved in one step.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SeriesChange {
    pub entries: Vec<EventEntry>,
    pub plan: SeriesPlan,
}
