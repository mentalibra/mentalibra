//! Creates the entry of a device that joins the household.

use mentalibra_core::household::{Device, JoiningIds, Member, MemberId};

use crate::{household_invitation_rules::HouseholdInvitationPurpose, waiting_request::WaitingJoin};

#[derive(Debug)]
pub struct DeviceFactory;

impl DeviceFactory {
    /// The new device and, if somebody new joins, the new member.
    ///
    /// `inviting_member` uses the device that invited.
    pub fn create(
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
            joined_with_sheet: None,
            name: waiting.request.device_name.clone(),
            public_keys: waiting.request.public_keys,
        };
        (member, device)
    }
}
