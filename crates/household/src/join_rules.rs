//! What has to be decided when a device joins.

use crate::{household_invitation_rules::HouseholdInvitationPurpose, waiting_request::WaitingJoin};

/// The private area has to be opened first.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PrivateAreaLocked;

/// Decides about a device that wants to join.
#[derive(Debug)]
pub struct JoinRules;

impl JoinRules {
    /// Another device of the same member also gets the private area, so that
    /// one has to be open. Somebody new does not.
    pub fn check_shared_areas(
        waiting: &WaitingJoin,
        is_private_area_open: bool,
    ) -> Result<(), PrivateAreaLocked> {
        let needs_private_area = waiting.purpose == HouseholdInvitationPurpose::OwnDevice;
        if needs_private_area && !is_private_area_open {
            Err(PrivateAreaLocked)
        } else {
            Ok(())
        }
    }
}
