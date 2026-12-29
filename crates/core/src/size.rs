//! Sizes of shoes and clothes: plain data without behaviour.

use jiff::civil::Date;
use serde::{Deserialize, Serialize};

use crate::household::{MemberId, SizeId, Timestamp};

/// What is measured.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(tag = "kind", content = "value")]
pub enum SizeKind {
    Shoes,
    Clothes,
    /// In the words of the household, for example "Helmet".
    Other(String),
}

/// A size somebody had on one day. It never changes: whoever has grown gets
/// another one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SizeEntry {
    pub size_id: SizeId,
    /// A member or a cared-for person.
    pub person_id: MemberId,
    pub kind: SizeKind,
    /// As it stands on the label, for example "31" or "122/128".
    pub value: String,
    pub measured_on: Date,
    pub created_at: Timestamp,
    /// Then it goes with the answer and cannot be removed on its own.
    pub is_from_answer: bool,
}

/// A size as it was typed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SizeDraft {
    pub person_id: MemberId,
    pub kind: SizeKind,
    pub value: String,
    pub measured_on: Date,
}

/// Why a size cannot be saved with this input.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum SizeProblem {
    PersonMissing,
    LabelMissing,
    LabelTooLong,
    ValueMissing,
    ValueTooLong,
    DateInFuture,
}

#[cfg(test)]
pub(crate) mod test_data {
    use jiff::civil::date;

    use super::*;
    use crate::local_time::LocalTime;

    pub fn today() -> LocalTime {
        LocalTime {
            now: Timestamp { unix_millis: 9 },
            today: date(2026, 12, 29),
            time_zone: "UTC".to_owned(),
        }
    }

    pub fn draft() -> SizeDraft {
        SizeDraft {
            person_id: MemberId::from_bytes([3; 16]),
            kind: SizeKind::Shoes,
            value: "31".to_owned(),
            measured_on: date(2026, 10, 1),
        }
    }

    /// What `draft` becomes on that day.
    pub fn entry(number: u8) -> SizeEntry {
        let draft = draft();
        SizeEntry {
            size_id: SizeId::from_bytes([number; 16]),
            person_id: draft.person_id,
            kind: draft.kind,
            value: draft.value,
            measured_on: draft.measured_on,
            created_at: today().now,
            is_from_answer: false,
        }
    }
}
