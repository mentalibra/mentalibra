//! Data types of a cared-for person: plain data without behaviour.

use jiff::civil::Date;
use serde::{Deserialize, Serialize};

use crate::household::MemberId;

/// Somebody the household looks after, most often a child: without a device,
/// keys or a private area.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CaredForPerson {
    /// Tasks refer to members and cared-for persons alike.
    pub person_id: MemberId,
    pub name: String,
    pub birth_date: Option<Date>,
}

/// What the user typed about a cared-for person.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct CaredForPersonDraft {
    pub name: String,
    pub birth_date: Option<Date>,
}

/// Why a person cannot be saved with this input.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum PersonProblem {
    NameMissing,
    BirthDateInFuture,
}
