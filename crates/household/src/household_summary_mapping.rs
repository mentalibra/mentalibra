//! Turns a household into what the pages show about it.

use mentalibra_core::household::Household;

use crate::dialog::HouseholdSummary;

impl From<&Household> for HouseholdSummary {
    fn from(household: &Household) -> Self {
        Self {
            household_name: household.name.clone(),
            member_names: household
                .members
                .iter()
                .map(|member| member.name.clone())
                .collect(),
        }
    }
}
