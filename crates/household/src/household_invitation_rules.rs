//! What an invitation is for and how long it is valid.

use mentalibra_core::{
    device_log::JoinOffer,
    household::{Member, Timestamp},
    number_comparison::ComparisonNonce,
};
use mentalibra_store::keys::HouseholdInvitationSecret;

/// Who joins with the invitation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HouseholdInvitationPurpose {
    /// Another device of the inviting member.
    OwnDevice,
    /// Somebody who is not in the household yet.
    NewPerson { name: String },
    /// Somebody who lost every device and comes back with a new one.
    FormerMember(Member),
}

/// An invitation as the inviting device remembers it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HouseholdInvitation {
    pub secret: HouseholdInvitationSecret,
    /// The share of this device in the comparison number.
    pub nonce: ComparisonNonce,
    pub purpose: HouseholdInvitationPurpose,
    /// What the new device hears and agrees to.
    pub offer: JoinOffer,
    pub expires_at: Timestamp,
}

/// The invitation is too old.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Expired;

/// Decides whether an invitation is still valid.
#[derive(Debug)]
pub struct HouseholdInvitationRules;

impl HouseholdInvitationRules {
    /// The invitation, if it has not expired.
    pub fn check_invitation(
        invitation: &HouseholdInvitation,
        now: Timestamp,
    ) -> Result<&HouseholdInvitation, Expired> {
        if now < invitation.expires_at {
            Ok(invitation)
        } else {
            Err(Expired)
        }
    }
}

#[cfg(test)]
mod tests {
    use mentalibra_core::device_log::EntryId;
    use mentalibra_store::secret_provider::SecretProvider;

    use super::*;
    use crate::household_invitation_factory::HouseholdInvitationFactory;

    #[test]
    fn invitation_is_valid_for_exactly_ten_minutes() {
        let at = |unix_millis| Timestamp { unix_millis };
        let invitation = HouseholdInvitationFactory::create(
            HouseholdInvitationFactory::create_for_own_device(),
            EntryId([1; 32]),
            [2; 32],
            SecretProvider::draw_invitation_secret(),
            SecretProvider::draw_comparison_nonce(),
            at(1_000),
        );
        let check = |now| HouseholdInvitationRules::check_invitation(&invitation, at(now));
        assert_eq!(check(1_000), Ok(&invitation));
        assert_eq!(check(600_999), Ok(&invitation));
        assert_eq!(check(601_000), Err(Expired));
        assert_eq!(check(601_001), Err(Expired));
    }
}
