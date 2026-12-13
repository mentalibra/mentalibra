//! Data the pages show: plain data without behaviour.

use serde::Serialize;

/// What the pages show about a household.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct HouseholdSummary {
    pub household_name: String,
    pub member_names: Vec<String>,
}

/// Why a household cannot be founded with this input.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum InputProblem {
    HouseholdNameMissing,
    MemberNameMissing,
    DeviceNameMissing,
    PinTooShort,
}
