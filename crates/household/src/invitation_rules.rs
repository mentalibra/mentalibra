//! What an invitation is for and how long it is valid.

use mentalibra_core::household::Timestamp;
use mentalibra_store::keys::InvitationSecret;

/// Long enough to walk over to the other device, short enough to be useless
/// to anyone who finds the code later.
const VALID_FOR_MILLIS: i64 = 10 * 60 * 1000;

/// Who joins with the invitation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InvitationPurpose {
    /// Another device of the inviting member.
    OwnDevice,
    /// Somebody who is not in the household yet.
    NewPerson { name: String },
}

/// An invitation as the inviting device remembers it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Invitation {
    pub secret: InvitationSecret,
    pub purpose: InvitationPurpose,
    pub expires_at: Timestamp,
}

/// The invitation is too old.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Expired;

/// Plans invitations and decides whether they are still valid.
#[derive(Debug)]
pub struct InvitationRules;

impl InvitationRules {
    pub const fn plan_own_device() -> InvitationPurpose {
        InvitationPurpose::OwnDevice
    }

    pub fn plan_new_person(name: &str) -> InvitationPurpose {
        InvitationPurpose::NewPerson {
            name: name.trim().to_owned(),
        }
    }

    /// An invitation that is valid for ten minutes.
    pub const fn create_invitation(
        purpose: InvitationPurpose,
        secret: InvitationSecret,
        now: Timestamp,
    ) -> Invitation {
        Invitation {
            secret,
            purpose,
            expires_at: Timestamp {
                unix_millis: now.unix_millis + VALID_FOR_MILLIS,
            },
        }
    }

    /// The invitation, if it has not expired.
    pub fn check_invitation(
        invitation: &Invitation,
        now: Timestamp,
    ) -> Result<&Invitation, Expired> {
        if now < invitation.expires_at {
            Ok(invitation)
        } else {
            Err(Expired)
        }
    }
}

#[cfg(test)]
mod tests {
    use mentalibra_store::secret_provider::SecretProvider;

    use super::*;

    #[test]
    fn invitation_is_valid_for_exactly_ten_minutes() {
        let at = |unix_millis| Timestamp { unix_millis };
        let invitation = InvitationRules::create_invitation(
            InvitationRules::plan_own_device(),
            SecretProvider::draw_invitation_secret(),
            at(1_000),
        );
        let check = |now| InvitationRules::check_invitation(&invitation, at(now));
        assert_eq!(check(1_000), Ok(&invitation));
        assert_eq!(check(600_999), Ok(&invitation));
        assert_eq!(check(601_000), Err(Expired));
        assert_eq!(check(601_001), Err(Expired));
    }
}
