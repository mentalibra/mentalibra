//! Data the pages show: plain data without behaviour.

use mentalibra_core::household::{CodeLine, Timestamp};
use serde::Serialize;

/// What the pages show about a household.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct HouseholdSummary {
    pub household_name: String,
    pub member_names: Vec<String>,
}

/// A recovery sheet to print or copy by hand.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RecoverySheet {
    pub household_name: String,
    pub sheet_id: String,
    pub created_at: Timestamp,
    pub lines: Vec<CodeLine>,
}

/// Why a household cannot be founded with this input.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum InputProblem {
    HouseholdNameMissing,
    MemberNameMissing,
    DeviceNameMissing,
    PinTooShort,
}
