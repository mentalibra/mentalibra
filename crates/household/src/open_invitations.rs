//! The one invitation that is open right now.

use std::sync::{Arc, Mutex, PoisonError};

use crate::invitation_rules::Invitation;

/// Holds the open invitation, only in memory. Clones share it.
#[derive(Debug, Clone, Default)]
pub struct OpenInvitations {
    invitation: Arc<Mutex<Option<Invitation>>>,
}

impl OpenInvitations {
    /// Replaces an earlier invitation, whose code is worthless from now on.
    pub fn remember_invitation(&self, invitation: Invitation) {
        *self
            .invitation
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = Some(invitation);
    }

    /// The open invitation. It may have expired in the meantime.
    pub fn read_open_invitation(&self) -> Option<Invitation> {
        self.invitation
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }
}

#[cfg(test)]
mod tests {
    use mentalibra_core::household::Timestamp;
    use mentalibra_store::secret_provider::SecretProvider;

    use super::*;
    use crate::invitation_rules::InvitationRules;

    #[test]
    fn second_invitation_replaces_the_first() {
        let invitation = || {
            InvitationRules::create_invitation(
                InvitationRules::plan_own_device(),
                SecretProvider::draw_invitation_secret(),
                Timestamp { unix_millis: 0 },
            )
        };
        let (first, second) = (invitation(), invitation());
        let open = OpenInvitations::default();
        assert_eq!(open.read_open_invitation(), None);
        open.remember_invitation(first.clone());
        assert_eq!(open.read_open_invitation(), Some(first));
        open.clone().remember_invitation(second.clone());
        assert_eq!(open.read_open_invitation(), Some(second));
    }
}
