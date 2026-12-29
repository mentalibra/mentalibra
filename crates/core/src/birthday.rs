//! Birthdays: plain data without behaviour.
//!
//! A birthday is an ordinary event of the whole household that comes back
//! every year. What is here is how it got there.

use jiff::civil::Date;
use serde::{Deserialize, Serialize};

use crate::household::{EventId, MemberId, Timestamp};

/// A day that comes back every year.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct YearlyDate {
    pub day: i8,
    pub month: i8,
    /// Of birth, if somebody knows it.
    pub year: Option<i16>,
}

/// A birthday as it was chosen or typed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BirthdayDraft {
    /// Missing if somebody typed it.
    pub person_id: Option<MemberId>,
    pub name: String,
    pub birthday: YearlyDate,
    /// What the event is called, in the language of whoever adds it.
    pub title: String,
    /// Missing if there is none to think of.
    pub gift: Option<GiftPlan>,
}

/// That somebody has to think of a gift.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GiftPlan {
    /// What the task is called.
    pub title: String,
    pub days_before: u16,
}

/// A birthday to put into the calendar.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Birthday {
    pub event_id: EventId,
    pub person_id: Option<MemberId>,
    pub source: BirthdaySource,
    pub created_at: Timestamp,
}

/// What the event begins with. Whatever somebody changes about it later is
/// stored next to it and counts instead.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BirthdaySource {
    pub title: String,
    /// It comes back every year from then on.
    pub first_day: Date,
    pub gift: Option<GiftPlan>,
    /// No gift is due before that.
    pub added_on: Date,
}

/// Somebody whose birthday is known.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BirthdayCandidate {
    pub person_id: MemberId,
    pub name: String,
    pub birth_date: Date,
    /// It is in the calendar already.
    pub is_added: bool,
}

/// Why a birthday cannot be added with this input.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum BirthdayProblem {
    /// The household does not know them any more.
    PersonMissing,
    NameMissing,
    NameTooLong,
    NoSuchDate,
    LeadOutOfRange,
}
