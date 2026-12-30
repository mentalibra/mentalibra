//! Turns the purpose of an invitation into what the device log says.

use mentalibra_core::device_log::Ownership;

use crate::household_invitation_rules::HouseholdInvitationPurpose;

impl From<&HouseholdInvitationPurpose> for Ownership {
    fn from(purpose: &HouseholdInvitationPurpose) -> Self {
        match purpose {
            HouseholdInvitationPurpose::OwnDevice => Self::OwnDevice,
            // Nothing of the former devices proves who it is.
            HouseholdInvitationPurpose::NewPerson { .. }
            | HouseholdInvitationPurpose::FormerMember(_) => Self::NewPerson,
        }
    }
}
