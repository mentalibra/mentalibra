//! Creates invitations into the household.

use mentalibra_core::household::Timestamp;
use mentalibra_store::keys::HouseholdInvitationSecret;

use crate::household_invitation_rules::{HouseholdInvitation, HouseholdInvitationPurpose};

/// Long enough to walk over to the other device, short enough to be useless
/// to anyone who finds the code later.
const VALID_FOR_MILLIS: i64 = 10 * 60 * 1000;

#[derive(Debug)]
pub struct HouseholdInvitationFactory;

impl HouseholdInvitationFactory {
    /// The purpose of an invitation for another device of the same member.
    pub const fn create_for_own_device() -> HouseholdInvitationPurpose {
        HouseholdInvitationPurpose::OwnDevice
    }

    /// The purpose of an invitation for somebody new.
    pub fn create_for_person(name: &str) -> HouseholdInvitationPurpose {
        HouseholdInvitationPurpose::NewPerson {
            name: name.trim().to_owned(),
        }
    }

    /// An invitation that is valid for ten minutes.
    pub const fn create(
        purpose: HouseholdInvitationPurpose,
        secret: HouseholdInvitationSecret,
        now: Timestamp,
    ) -> HouseholdInvitation {
        HouseholdInvitation {
            secret,
            purpose,
            expires_at: Timestamp {
                unix_millis: now.unix_millis + VALID_FOR_MILLIS,
            },
        }
    }
}
