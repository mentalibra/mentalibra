//! Creates invitations into the household.

use mentalibra_core::{
    device_log::{EntryId, JoinOffer, Ownership},
    household::{Member, Timestamp},
    number_comparison::ComparisonNonce,
};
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

    /// The purpose of an invitation for somebody who comes back.
    pub const fn create_for_former_member(member: Member) -> HouseholdInvitationPurpose {
        HouseholdInvitationPurpose::FormerMember(member)
    }

    /// An invitation by the device with this endpoint key that is valid for
    /// ten minutes.
    pub fn create(
        purpose: HouseholdInvitationPurpose,
        household_anchor: EntryId,
        added_by: [u8; 32],
        secret: HouseholdInvitationSecret,
        nonce: ComparisonNonce,
        now: Timestamp,
    ) -> HouseholdInvitation {
        HouseholdInvitation {
            secret,
            nonce,
            offer: JoinOffer {
                household_anchor,
                added_by,
                ownership: Ownership::from(&purpose),
            },
            purpose,
            expires_at: Timestamp {
                unix_millis: now.unix_millis + VALID_FOR_MILLIS,
            },
        }
    }
}
