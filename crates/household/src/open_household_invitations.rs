//! The one invitation that is open right now.

use std::sync::{Arc, Mutex, PoisonError};

use crate::household_invitation_rules::HouseholdInvitation;

/// Holds the open invitation, only in memory. Clones share it.
#[derive(Debug, Clone, Default)]
pub struct OpenHouseholdInvitations {
    invitation: Arc<Mutex<Option<HouseholdInvitation>>>,
}

impl OpenHouseholdInvitations {
    /// Replaces an earlier invitation, whose code is worthless from now on.
    pub fn remember_invitation(&self, invitation: HouseholdInvitation) {
        *self
            .invitation
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = Some(invitation);
    }

    /// Ends the invitation. Its code is worthless from now on.
    pub fn close_invitation(&self) {
        *self
            .invitation
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = None;
    }

    /// The open invitation. It may have expired in the meantime.
    pub fn read_open_invitation(&self) -> Option<HouseholdInvitation> {
        self.invitation
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }
}

#[cfg(test)]
mod tests {
    use mentalibra_core::device_log::EntryId;
    use mentalibra_core::household::Timestamp;
    use mentalibra_store::secret_provider::SecretProvider;

    use super::*;
    use crate::household_invitation_factory::HouseholdInvitationFactory;

    #[test]
    fn second_invitation_replaces_the_first() {
        let invitation = || {
            HouseholdInvitationFactory::create(
                HouseholdInvitationFactory::create_for_own_device(),
                EntryId([1; 32]),
                [2; 32],
                SecretProvider::draw_invitation_secret(),
                Timestamp { unix_millis: 0 },
            )
        };
        let (first, second) = (invitation(), invitation());
        let open = OpenHouseholdInvitations::default();
        assert_eq!(open.read_open_invitation(), None);
        open.remember_invitation(first.clone());
        assert_eq!(open.read_open_invitation(), Some(first));
        open.clone().remember_invitation(second.clone());
        assert_eq!(open.read_open_invitation(), Some(second));
        open.close_invitation();
        assert_eq!(open.read_open_invitation(), None);
    }
}
