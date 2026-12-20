//! What two devices tell each other when one joins.

use mentalibra_core::household::{Device, JoinRequest, JoiningIds, Member, MemberId};
use mentalibra_store::keys::{DeviceSecrets, JoiningDevice};

use crate::{
    dialog::JoinRequestSummary, household_invitation_rules::HouseholdInvitationPurpose,
    waiting_request::WaitingJoin,
};

/// The private area has to be opened first.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PrivateAreaLocked;

/// Composes and reads what is exchanged when a device joins.
#[derive(Debug)]
pub struct JoinRules;

impl JoinRules {
    /// The request of a new device. Only the public keys leave it.
    pub fn compose_join_request(device_secrets: DeviceSecrets, device_name: &str) -> JoiningDevice {
        JoiningDevice {
            request: JoinRequest {
                device_name: device_name.trim().to_owned(),
                public_keys: device_secrets.public_keys(),
            },
            device_secrets,
        }
    }

    /// What the page asks about.
    pub fn summarize_join_request(waiting: &WaitingJoin) -> JoinRequestSummary {
        JoinRequestSummary {
            request_id: waiting.request_id,
            device_name: waiting.request.device_name.clone(),
            person_name: match &waiting.purpose {
                HouseholdInvitationPurpose::OwnDevice => None,
                HouseholdInvitationPurpose::NewPerson { name } => Some(name.clone()),
            },
        }
    }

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

    /// The new device and, if somebody new joins, the new member.
    ///
    /// `inviting_member` uses the device that invited.
    pub fn plan_entries(
        waiting: &WaitingJoin,
        ids: &JoiningIds,
        inviting_member: MemberId,
    ) -> (Option<Member>, Device) {
        let member = match &waiting.purpose {
            HouseholdInvitationPurpose::OwnDevice => None,
            HouseholdInvitationPurpose::NewPerson { name } => Some(Member {
                member_id: ids.member_id,
                name: name.clone(),
            }),
        };
        let device = Device {
            device_id: ids.device_id,
            member_id: member
                .as_ref()
                .map_or(inviting_member, |member| member.member_id),
            removal: None,
            name: waiting.request.device_name.clone(),
            public_keys: waiting.request.public_keys,
        };
        (member, device)
    }
}
